//! Alles buiten de launcher: het systeem, GitHub en de klok. De regels van de launcher
//! staan in `mod.rs` en gebruiken alleen dit, zodat een test ze kan nalopen zonder iets
//! te installeren.

use crate::catalog::{self, App};
use crate::download::{self, Download};
use crate::installed::{self, Installation, Installed};
use crate::problem::Problem;
use crate::release::{self, File, Release};
use crate::setup::{Scope, Setup};
use crate::{ai, folders, system};
use std::any::Any;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Hoeveel er binnen is, en hoeveel het wordt. `false`: stop.
pub type Progress<'a> = &'a mut dyn FnMut(u64, Option<u64>) -> bool;

pub trait World: Send + Sync {
    fn installed(&self) -> Installed;
    fn releases(&self, apps: &[&App]) -> BTreeMap<String, Result<Release, Problem>>;
    fn download(&self, app: &App, file: &File, progress: Progress) -> Result<Download, Problem>;
    /// `over`: de installatie die ermee bijgewerkt wordt. `Ok(true)`: Windows moet eerst
    /// opnieuw opstarten.
    fn install(&self, app: &App, setup: &Path, over: Option<&Installation>) -> Result<bool, Problem>;
    fn uninstall(&self, app: &App, installation: &Installation) -> Result<(), Problem>;
    fn is_running(&self, program: &Path) -> bool;
    fn start(&self, program: &Path) -> Result<(), Problem>;
    /// Hoe de launcher zelf geïnstalleerd is; `None` als iets anders hem bijwerkt, zoals
    /// de snap of het pakketbeheer van Linux.
    fn own_setup(&self) -> Option<(Setup, Scope)>;
    /// Zet de nieuwe launcher op de plek van deze.
    fn replace_self(&self, setup: Setup, download: Download) -> Result<Next, Problem>;
    /// Zolang dit bestaat, doet geen andere launcher iets met deze app.
    fn claim(&self, app: &App) -> Result<Box<dyn Any>, Problem>;
    /// Zolang dit bestaat, gebruikt een AI de app niet.
    fn keep_ai_away(&self, app: &App, programs: &[PathBuf]) -> Box<dyn Any>;
    /// Laat de verbinding met AI weten welke apps er staan.
    fn tell_ai(&self, installed: &Installed);
    /// Seconden sinds 1970.
    fn now(&self) -> u64;
    fn sleep(&self, time: Duration);
}

/// Wat er na het bijwerken van de launcher zelf moet gebeuren.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Sluit; de setup wacht daarop en start de nieuwe launcher.
    Quit,
    /// Start opnieuw: de nieuwe staat er al.
    #[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "alleen een AppImage vervangt zichzelf"))]
    Restart,
}

pub struct Computer;

impl Computer {
    /// Een slot dat ook voor een andere launcher op deze computer geldt, zoals die op de
    /// opdrachtregel.
    fn lock(name: &str) -> Option<std::fs::File> {
        let folder = folders::state()?.join("locks");
        std::fs::create_dir_all(&folder).ok()?;
        std::fs::File::create(folder.join(name)).ok()
    }

    /// Eén setup tegelijk op de hele computer; Windows staat er ook maar één toe.
    fn turn() -> Option<std::fs::File> {
        Self::lock("setup").filter(|file| file.lock().is_ok())
    }
}

impl World for Computer {
    fn installed(&self) -> Installed {
        installed::scan()
    }

    fn releases(&self, apps: &[&App]) -> BTreeMap<String, Result<Release, Problem>> {
        release::fetch(apps.iter().copied())
    }

    fn download(&self, app: &App, file: &File, progress: Progress) -> Result<Download, Problem> {
        download::fetch(app, file, progress)
    }

    fn install(&self, app: &App, setup: &Path, over: Option<&Installation>) -> Result<bool, Problem> {
        let _turn = Self::turn();
        let kind = Setup::of(setup)?;
        if kind == Setup::AppImage {
            #[cfg(target_os = "linux")]
            return installed::linux::place(app, setup).map(|()| false);
        }
        // Zegt het bestand iets anders dan het register, dan zou de app er twee keer op komen.
        if over.is_some_and(|o| o.setup != kind) {
            return Err(Problem::NoMatchingSetup);
        }
        let _ = app;
        kind.verdict(system::run(&kind.install(setup, over.map(|o| o.scope)))?)
    }

    fn uninstall(&self, app: &App, installation: &Installation) -> Result<(), Problem> {
        let _turn = Self::turn();
        #[cfg(target_os = "linux")]
        if installation.setup == Setup::AppImage {
            return installed::linux::remove(app);
        }
        let _ = app;
        let command = installation.uninstall.as_deref().ok_or(Problem::CannotTell)?;
        installation.setup.verdict(system::run(&installation.setup.uninstall(command))?).map(drop)
    }

    fn is_running(&self, program: &Path) -> bool {
        system::is_running(program)
    }

    fn start(&self, program: &Path) -> Result<(), Problem> {
        system::start(program)
    }

    fn own_setup(&self) -> Option<(Setup, Scope)> {
        let own = folders::own_program().ok()?;
        if cfg!(target_os = "linux") {
            return own.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage")).then_some((Setup::AppImage, Scope::User));
        }
        let in_folder = |name: &str| std::env::var_os(name).is_some_and(|folder| own.starts_with(folder));
        if own.with_file_name("uninstall.exe").is_file() && in_folder("LOCALAPPDATA") {
            Some((Setup::Nsis, Scope::User))
        } else {
            in_folder("ProgramFiles").then_some((Setup::Msi, Scope::Machine))
        }
    }

    fn replace_self(&self, setup: Setup, download: Download) -> Result<Next, Problem> {
        // Zo merken de apps niet dat de launcher even weg is.
        ai::announce();
        // Een AI houdt anders het programma voor de opdrachtregel bezet.
        let away = ai::pause(&catalog::launcher().id, &[]);
        #[cfg(target_os = "linux")]
        if setup == Setup::AppImage {
            return installed::linux::replace(&folders::own_program()?, &download.file).map(|()| Next::Restart);
        }
        if Setup::of(&download.file)? != setup {
            return Err(Problem::NoMatchingSetup);
        }
        // De setup wacht tot deze launcher dicht is. Die van Tauri start met `/R` daarna
        // de nieuwe.
        let mut call = setup.install(&download.keep(), Some(Scope::User));
        if setup == Setup::Nsis {
            call.args.push("/R".into());
        }
        std::process::Command::new(call.program).args(call.args).spawn().map_err(|e| Problem::failed("setup", e))?;
        // Tot de nieuwe launcher start.
        away.keep();
        Ok(Next::Quit)
    }

    fn claim(&self, app: &App) -> Result<Box<dyn Any>, Problem> {
        match Self::lock(&app.id) {
            Some(file) if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) => Err(Problem::Busy),
            file => Ok(Box::new(file)),
        }
    }

    fn keep_ai_away(&self, app: &App, programs: &[PathBuf]) -> Box<dyn Any> {
        Box::new(ai::pause(&app.id, programs))
    }

    fn tell_ai(&self, installed: &Installed) {
        ai::set_apps(installed);
    }

    fn now(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Voor deze gebruiker, zonder toestemming van Windows bij te werken.
pub fn without_questions(app: &App, installation: &Installation) -> bool {
    installation.scope == Scope::User && installation.setup != Setup::Msi && !app.allow_unsigned
}
