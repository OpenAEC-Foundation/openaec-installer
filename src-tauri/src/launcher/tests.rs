//! De regels van de launcher, op een nagemaakte computer: zonder schijf, netwerk of
//! setups, en met een klok die doorloopt als er gewacht wordt.

use super::*;
use crate::release::Format;
use crate::setup::Scope;
use std::any::Any;
use std::path::Path;

const APP: &str = "open-calc-studio";
const OTHER: &str = "open-geotechniek-studio";

#[derive(Default)]
struct Pc {
    installed: Installed,
    releases: BTreeMap<String, Result<Release, Problem>>,
    /// Welke programma's openstaan, en tot wanneer.
    open: BTreeMap<PathBuf, Duration>,
    clock: Duration,
    /// Wat er achter elkaar gebeurde.
    log: Vec<String>,
    download: Option<Problem>,
    install: Option<Problem>,
    /// Wat er de volgende keer bij het openen misgaat.
    start: Option<Problem>,
    /// Draait zonder venster, en of ze haar werk kwijt kan.
    headless: Option<bool>,
    /// Zo vaak is een andere setup nog bezig; daarna gaat dit programma open.
    others: u32,
    opened_meanwhile: Option<&'static str>,
    /// Doe dit na de eerstvolgende download.
    after_download: Option<Box<dyn FnOnce(&mut Pc) + Send>>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Pc>>);

impl Fake {
    fn pc(&self) -> MutexGuard<'_, Pc> {
        lock(&self.0)
    }

    fn log(&self) -> Vec<String> {
        std::mem::take(&mut self.pc().log)
    }

    fn launcher(&self) -> Arc<Launcher> {
        let launcher = Arc::new(Launcher::with(Box::new(self.clone()), Store(None), || {}));
        launcher.open();
        self.log();
        launcher
    }
}

impl World for Fake {
    fn installed(&self) -> Installed {
        self.pc().installed.clone()
    }

    fn releases(&self, apps: &[&App]) -> BTreeMap<String, Result<Release, Problem>> {
        let mut pc = self.pc();
        pc.log.push(format!("ask {}", apps.len()));
        apps.iter().map(|a| (a.id.clone(), pc.releases.get(&a.id).cloned().unwrap_or(Err(Problem::NoReleases)))).collect()
    }

    fn download(&self, _: &App, file: &File, progress: world::Progress) -> Result<Download, Problem> {
        if !progress(1, Some(2)) {
            return Err(Problem::Cancelled);
        }
        let mut pc = self.pc();
        pc.log.push(format!("download {}", file.name));
        if let Some(after) = pc.after_download.take() {
            after(&mut pc);
        }
        pc.download.clone().map_or_else(|| Ok(Download::fake(file.name.clone().into())), Err)
    }

    fn install(&self, app: &App, setup: &Path, over: Option<&Installation>) -> Result<bool, Problem> {
        let mut pc = self.pc();
        pc.log.push(format!("install {}", setup.display()));
        if let Some(problem) = pc.install.clone() {
            return Err(problem);
        }
        let version = pc.releases[&app.id].clone()?.version;
        let copies = pc.installed.entry(app.id.clone()).or_default();
        match copies.iter_mut().find(|i| over.is_some_and(|o| *i == o) && i.old_name.is_none()) {
            Some(copy) => copy.version = Some(version),
            None => copies.push(copy(&version, "C:/new.exe", Scope::User, Setup::Nsis)),
        }
        Ok(false)
    }

    fn uninstall(&self, app: &App, installation: &Installation) -> Result<(), Problem> {
        let mut pc = self.pc();
        pc.log.push(format!("uninstall {}", installation.program.as_deref().unwrap_or(Path::new("?")).display()));
        pc.installed.get_mut(&app.id).unwrap().retain(|i| i != installation);
        Ok(())
    }

    fn turn(&self) -> Option<Box<dyn Any>> {
        let mut pc = self.pc();
        if pc.others == 0 {
            return Some(Box::new(()));
        }
        pc.others -= 1;
        if let Some(program) = pc.opened_meanwhile.filter(|_| pc.others == 0) {
            let until = pc.clock + Duration::from_secs(30);
            pc.open.insert(program.into(), until);
        }
        None
    }

    fn is_running(&self, program: &Path) -> bool {
        let pc = self.pc();
        pc.open.get(program).is_some_and(|until| pc.clock < *until)
    }

    fn start(&self, program: &Path) -> Result<(), Problem> {
        let mut pc = self.pc();
        pc.log.push(format!("start {}", program.display()));
        pc.start.take().map_or(Ok(()), Err)
    }

    fn own_setup(&self) -> Option<(Setup, Scope)> {
        Some((Setup::Nsis, Scope::User))
    }

    fn replace_self(&self, _: Setup, download: Download) -> Result<Next, Problem> {
        self.pc().log.push(format!("replace {}", download.file.display()));
        Ok(Next::Quit)
    }

    fn claim(&self, _: &App) -> Result<Box<dyn Any>, Problem> {
        Ok(Box::new(()))
    }

    fn keep_ai_away(&self, _: &App, _: &[PathBuf]) -> Box<dyn Any> {
        Box::new(())
    }

    fn stop_headless(&self, _: &App) -> Result<(), Problem> {
        let mut pc = self.pc();
        match pc.headless {
            Some(false) => return Err(Problem::UnsavedInBackground),
            Some(true) => pc.log.push("saved".into()),
            None => {}
        }
        pc.headless = None;
        Ok(())
    }

    fn tell_ai(&self, _: &Installed) {}

    fn now(&self) -> u64 {
        1_000_000 + self.pc().clock.as_secs()
    }

    fn sleep(&self, time: Duration) {
        self.pc().clock += time;
        std::thread::yield_now();
    }
}

fn copy(version: &str, program: &str, scope: Scope, setup: Setup) -> Installation {
    Installation { version: Some(version.into()), program: Some(program.into()), scope, setup, old_name: None, uninstall: None }
}

fn release(version: &str) -> Release {
    let file = |format, name: &str| File { format, for_user: false, name: format!("{name}-{version}"), url: String::new(), size: Some(5), signature: None };
    Release { version: version.into(), page_url: Some("https://x".into()), published_at: None, files: vec![file(Format::Exe, "exe"), file(Format::Msi, "msi")] }
}

/// Een computer met deze installaties van `APP`, en versie 2 als nieuwste.
fn with(copies: Vec<Installation>) -> Fake {
    let fake = Fake::default();
    fake.pc().releases.insert(APP.into(), Ok(release("2.0")));
    if !copies.is_empty() {
        fake.pc().installed.insert(APP.into(), copies);
    }
    fake
}

fn one() -> Vec<Installation> {
    vec![copy("1.0", "C:/calc.exe", Scope::User, Setup::Nsis)]
}

fn open(fake: &Fake, program: &str, seconds: u64) {
    let until = fake.pc().clock + Duration::from_secs(seconds);
    fake.pc().open.insert(program.into(), until);
}

fn view(launcher: &Launcher, id: &str) -> snapshot::View {
    launcher.snapshot().apps.into_iter().find(|a| a.id == id).unwrap()
}

fn updated(reopened: bool) -> Result<Done, Problem> {
    Ok(Done::Updated { version: "2.0".into(), reopened, restart: false })
}

#[test]
fn installs_and_then_shows_it() {
    let fake = with(vec![]);
    let launcher = fake.launcher();
    let before = view(&launcher, APP);
    assert_eq!((before.status, before.latest.as_deref(), before.ready, before.size), (snapshot::Status::NotInstalled, Some("2.0"), true, Some(5)));
    assert_eq!(launcher.install(APP, Who::Person), Ok(Done::Installed { version: "2.0".into(), restart: false }));
    assert_eq!(fake.log(), ["download exe-2.0", "install exe-2.0"]);
    let after = view(&launcher, APP);
    assert_eq!((after.status, after.version.as_deref(), after.work), (snapshot::Status::Installed, Some("2.0"), None));
    assert!(matches!(after.last, Some(snapshot::Last::Done(Done::Installed { .. }))));
    // Nog een keer is een update, en er valt niets bij te werken.
    assert_eq!(launcher.install(APP, Who::Person), Ok(Done::Current { version: "2.0".into() }));
    assert_eq!(launcher.install("nope", Who::Person), Err(Problem::UnknownApp { id: "nope".into() }));
    assert_eq!(launcher.install(OTHER, Who::Person), Err(Problem::NoReleases));
}

#[test]
fn waits_until_the_person_closed_the_app_and_opens_it_again() {
    let fake = with(one());
    let launcher = fake.launcher();
    open(&fake, "C:/calc.exe", 30);
    assert_eq!(launcher.update(APP, Who::Person), updated(true));
    assert_eq!(fake.log(), ["download exe-2.0", "install exe-2.0", "start C:/calc.exe"]);
    assert!(fake.pc().clock >= Duration::from_secs(30));
    // Dicht: dan blijft ze dicht.
    let fake = with(one());
    assert_eq!(fake.launcher().update(APP, Who::Person), updated(false));
    assert_eq!(fake.log(), ["download exe-2.0", "install exe-2.0"]);
}

#[test]
fn what_needs_permission_goes_first() {
    let two = || with(vec![copy("1.0", "C:/mine.exe", Scope::User, Setup::Nsis), copy("1.0", "C:/all.exe", Scope::Machine, Setup::Msi)]);
    let fake = two();
    assert_eq!(fake.launcher().uninstall(APP), Ok(Done::Removed));
    assert_eq!(fake.log(), ["uninstall C:/all.exe", "uninstall C:/mine.exe"]);
    let fake = two();
    let launcher = fake.launcher();
    fake.pc().install = Some(Problem::NoPermission);
    assert_eq!(launcher.update(APP, Who::Person), Err(Problem::NoPermission));
    assert_eq!(fake.log(), ["download msi-2.0", "install msi-2.0"]);
}

#[test]
fn work_without_a_window_is_saved_first() {
    for who in [Who::Person, Who::Nobody] {
        let fake = with(one());
        let launcher = fake.launcher();
        fake.pc().headless = Some(true);
        assert_eq!(launcher.update(APP, who), updated(false));
        assert_eq!(fake.log(), ["download exe-2.0", "saved", "install exe-2.0"]);
        fake.pc().headless = Some(true);
        assert_eq!(launcher.uninstall(APP), Ok(Done::Removed));
        assert_eq!(fake.log(), ["saved", "uninstall C:/calc.exe"]);
        // Kan ze het nergens kwijt, dan blijft alles zoals het is.
        let fake = with(one());
        let launcher = fake.launcher();
        fake.pc().headless = Some(false);
        assert_eq!(launcher.update(APP, who), Err(Problem::UnsavedInBackground));
        assert_eq!(launcher.uninstall(APP), Err(Problem::UnsavedInBackground));
        assert_eq!(fake.log(), ["download exe-2.0"]);
    }
}

#[test]
fn nobody_watching_leaves_an_open_app_alone() {
    let fake = with(one());
    let launcher = fake.launcher();
    open(&fake, "C:/calc.exe", 30);
    assert_eq!(launcher.update(APP, Who::Nobody), Err(Problem::Open));
    assert!(fake.log().is_empty());
    // Ze ging open tijdens het downloaden.
    let fake = with(one());
    let launcher = fake.launcher();
    fake.pc().after_download = Some(Box::new(|pc| {
        pc.open.insert("C:/calc.exe".into(), Duration::from_secs(9999));
    }));
    assert_eq!(launcher.update(APP, Who::Nobody), Err(Problem::Open));
    assert_eq!(fake.log(), ["download exe-2.0"]);
}

#[test]
fn an_app_opened_during_another_setup_is_not_closed() {
    let new = |opened: &'static str| {
        let fake = with(vec![copy("1.0", "C:/calc.exe", Scope::User, Setup::Nsis), copy("2.0", "D:/calc.exe", Scope::Machine, Setup::Nsis)]);
        let launcher = fake.launcher();
        fake.pc().others = 3;
        fake.pc().opened_meanwhile = Some(opened);
        (fake, launcher)
    };
    // Ook niet als het de andere installatie is: een setup sluit soms alles met die naam.
    for program in ["C:/calc.exe", "D:/calc.exe"] {
        let (fake, launcher) = new(program);
        assert!(matches!(launcher.update(APP, Who::Person), Ok(Done::Updated { reopened: true, .. })));
        assert!(fake.pc().clock >= Duration::from_secs(30));
        let (fake, launcher) = new(program);
        assert_eq!(launcher.update(APP, Who::Nobody), Err(Problem::Open));
        assert_eq!(fake.log(), ["download exe-2.0"]);
        let (fake, launcher) = new(program);
        assert_eq!(launcher.uninstall(APP), Err(Problem::Open));
        assert!(fake.log().is_empty());
    }
    // Zonder bekend programma is niet te zien of de app openstaat.
    let fake = with(vec![Installation { program: None, ..one().remove(0) }]);
    assert_eq!(fake.launcher().update(APP, Who::Person), Err(Problem::CannotTell));
}

#[test]
fn the_launcher_does_not_close_while_it_is_busy() {
    let fake = with(one());
    let own = catalog::launcher().id.clone();
    fake.pc().releases.insert(own, Ok(release("9999.0")));
    let launcher = fake.launcher();
    open(&fake, "C:/calc.exe", u64::MAX / 4);
    let updating = std::thread::spawn({
        let launcher = launcher.clone();
        move || launcher.update(APP, Who::Person)
    });
    while view(&launcher, APP).work != Some(Step::Waiting) {
        std::thread::yield_now();
    }
    assert!(launcher.working());
    assert_eq!(launcher.update_self(&|| Ok(())), Err(Problem::OtherSetup));
    launcher.cancel(APP);
    let _ = updating.join();
    assert_eq!(launcher.update_self(&|| Err(Problem::Unsaved)), Err(Problem::Unsaved));
    fake.pc().others = 1;
    assert_eq!(launcher.update_self(&|| Ok(())), Err(Problem::OtherSetup));
    assert!(!launcher.working());
    fake.log();
    fake.pc().headless = Some(true);
    assert_eq!(launcher.update_self(&|| Ok(())), Ok(Next::Quit));
    assert_eq!(fake.log(), ["download exe-9999.0", "saved", "replace exe-9999.0"]);
}

#[test]
fn an_app_that_asked_always_comes_back_once() {
    // Zoals op Windows gezien: de download mislukt terwijl de app nog aan het sluiten is.
    for (closes_after, starts) in [(0, true), (4, true), (3600, false)] {
        let fake = with(one());
        let launcher = fake.launcher();
        fake.pc().download = Some(Problem::Offline);
        open(&fake, "C:/calc.exe", closes_after);
        assert_eq!(launcher.update(APP, Who::FromApp), Err(Problem::Offline));
        assert_eq!(fake.log().contains(&"start C:/calc.exe".to_string()), starts, "{closes_after}");
    }
    // Er viel niets bij te werken, of het lukte: ook dan.
    let fake = with(vec![copy("2.0", "C:/calc.exe", Scope::User, Setup::Nsis)]);
    assert_eq!(fake.launcher().update(APP, Who::FromApp), Ok(Done::Current { version: "2.0".into() }));
    assert_eq!(fake.log(), ["ask 1", "start C:/calc.exe"]);
    let fake = with(one());
    assert_eq!(fake.launcher().update(APP, Who::FromApp), updated(true));
    assert_eq!(fake.log(), ["ask 1", "download exe-2.0", "install exe-2.0", "start C:/calc.exe"]);
}

#[test]
fn cancel_stops_the_waiting_and_changes_nothing() {
    let fake = with(one());
    let launcher = fake.launcher();
    open(&fake, "C:/calc.exe", u64::MAX / 4);
    let updating = std::thread::spawn({
        let launcher = launcher.clone();
        move || launcher.update(APP, Who::FromApp)
    });
    while view(&launcher, APP).work != Some(Step::Waiting) {
        std::thread::yield_now();
    }
    assert_eq!(launcher.uninstall(APP), Err(Problem::Busy));
    launcher.cancel(APP);
    assert_eq!(updating.join().unwrap(), Err(Problem::Cancelled));
    assert_eq!(fake.log(), ["ask 1", "download exe-2.0"]);
}

#[test]
fn every_old_installation_with_its_own_kind_of_setup() {
    let fake = with(vec![copy("1.0", "C:/a.exe", Scope::User, Setup::Nsis), copy("1.5", "C:/b.exe", Scope::Machine, Setup::Msi), copy("2.0", "C:/c.exe", Scope::Machine, Setup::Nsis)]);
    let launcher = fake.launcher();
    assert_eq!(view(&launcher, APP).version.as_deref(), Some("1.0"));
    assert_eq!(launcher.update(APP, Who::Person), updated(false));
    assert_eq!(fake.log(), ["download msi-2.0", "install msi-2.0", "download exe-2.0", "install exe-2.0"]);
    // Past er geen setup bij een van de twee, dan gebeurt er niets.
    let fake = with(one());
    fake.pc().releases.get_mut(APP).unwrap().as_mut().unwrap().files.remove(0);
    let launcher = fake.launcher();
    assert!(!view(&launcher, APP).ready);
    assert_eq!(launcher.update(APP, Who::Person), Err(Problem::NoMatchingSetup));
    assert!(fake.log().is_empty());
}

#[test]
fn an_app_with_a_new_name_replaces_the_old_one() {
    let old = Installation { old_name: Some("Old Name".into()), ..copy("1.0", "C:/old.exe", Scope::User, Setup::Nsis) };
    let fake = with(vec![old.clone()]);
    open(&fake, "C:/old.exe", 5);
    assert_eq!(fake.launcher().update(APP, Who::Person), updated(true));
    assert_eq!(fake.log(), ["download exe-2.0", "install exe-2.0", "uninstall C:/old.exe", "start C:/new.exe"]);
    // Mislukt de update, dan blijft de oude staan.
    let fake = with(vec![old]);
    fake.pc().install = Some(Problem::SetupFailed { exit: 7 });
    assert_eq!(fake.launcher().update(APP, Who::Person), Err(Problem::SetupFailed { exit: 7 }));
    assert_eq!(fake.log(), ["download exe-2.0", "install exe-2.0"]);
}

#[test]
fn a_release_that_cannot_be_trusted_is_not_offered_again() {
    let fake = with(one());
    let launcher = fake.launcher();
    launcher.set_settings(|s| s.automatic = true);
    fake.pc().download = Some(Problem::NotSigned);
    assert_eq!(launcher.update(APP, Who::Person), Err(Problem::NotSigned));
    assert!(!view(&launcher, APP).ready && launcher.news().is_empty() && launcher.update_all(Who::Person).is_empty());
    fake.log();
    launcher.tick();
    assert!(fake.log().is_empty());
    // Het kan aan het netwerk gelegen hebben: na een dag, of als iemand erom vraagt, weer.
    launcher.check_now();
    assert!(view(&launcher, APP).ready);
    assert_eq!(launcher.update(APP, Who::Person), Err(Problem::NotSigned));
    fake.pc().clock += Duration::from_secs(DAY);
    launcher.set_settings(|s| s.automatic = false);
    launcher.tick();
    assert!(view(&launcher, APP).ready);
    // De volgende versie krijgt een nieuwe kans.
    fake.pc().releases.insert(APP.into(), Ok(release("3.0")));
    launcher.check_now();
    assert!(view(&launcher, APP).ready);
}

#[test]
fn updates_by_itself_only_what_nobody_notices() {
    let run = |copies: Vec<Installation>, automatic| {
        let fake = with(copies);
        let launcher = fake.launcher();
        launcher.set_settings(|s| s.automatic = automatic);
        launcher.tick();
        fake.log().len()
    };
    assert_eq!(run(one(), true), 2);
    assert_eq!(run(one(), false), 0);
    assert_eq!(run(vec![copy("1.0", "C:/a.exe", Scope::Machine, Setup::Nsis)], true), 0);
    assert_eq!(run(vec![copy("1.0", "C:/a.exe", Scope::User, Setup::Msi)], true), 0);
    // Zonder sleutel is een AppImage niet te controleren: alleen als iemand klikt.
    assert_eq!(run(vec![copy("1.0", "/apps/calc.AppImage", Scope::User, Setup::AppImage)], true), 0);

    // Een app die openstaat komt later weer, een update die mislukte niet.
    let fake = with(one());
    let launcher = fake.launcher();
    launcher.set_settings(|s| s.automatic = true);
    open(&fake, "C:/calc.exe", 30);
    launcher.tick();
    assert!(fake.log().is_empty() && view(&launcher, APP).last.is_none());
    fake.pc().clock += Duration::from_secs(60);
    fake.pc().install = Some(Problem::SetupFailed { exit: 7 });
    launcher.tick();
    assert_eq!(fake.log().len(), 2);
    launcher.tick();
    assert!(fake.log().is_empty());
}

#[test]
fn says_so_when_an_update_does_not_go_by_itself() {
    let new = || {
        let fake = with(one());
        let launcher = fake.launcher();
        launcher.set_settings(|s| s.automatic = true);
        (fake, launcher)
    };
    // Geen internet: de volgende keer weer, en geen nieuws.
    let (fake, launcher) = new();
    fake.pc().download = Some(Problem::Offline);
    launcher.tick();
    assert!(launcher.news().is_empty() && view(&launcher, APP).last.is_none());
    fake.pc().download = None;
    launcher.tick();
    assert_eq!(fake.log(), ["download exe-2.0", "download exe-2.0", "install exe-2.0"]);
    // Mislukt: dan moet iemand kijken.
    let (fake, launcher) = new();
    fake.pc().install = Some(Problem::SetupFailed { exit: 7 });
    launcher.tick();
    assert_eq!(launcher.news().len(), 1);
    // De app staat altijd open, zoals een in de tray.
    let (fake, launcher) = new();
    open(&fake, "C:/calc.exe", u64::MAX / 4);
    launcher.tick();
    assert!(launcher.news().is_empty());
    fake.pc().clock += Duration::from_secs(DAY);
    launcher.tick();
    assert_eq!(launcher.news().len(), 1);
}

#[test]
fn two_launchers_do_not_undo_each_other() {
    let folder = tempfile::tempdir().unwrap();
    let fake = with(one());
    let new = || Launcher::with(Box::new(fake.clone()), Store(Some(folder.path().into())), || {});
    let (window, command) = (new(), new());
    window.open();
    window.set_settings(|s| s.automatic = true);
    command.set_settings(|s| s.tray = true);
    command.set_settings(|s| s.automatic = false);
    window.tick();
    assert_eq!((window.settings().automatic, window.settings().tray), (false, true));
    window.set_settings(|s| s.notify = false);
    command.scan();
    assert_eq!(command.settings(), Settings { notify: false, tray: true, ..Settings::default() });
    fake.pc().download = Some(Problem::NotSigned);
    command.check(0);
    let _ = command.update(APP, Who::Nobody);
    window.scan();
    assert!(!view(&window, APP).ready);
}

#[test]
fn an_app_that_is_open_does_not_hold_up_the_others() {
    let fake = with(one());
    fake.pc().releases.insert(OTHER.into(), Ok(release("2.0")));
    fake.pc().installed.insert(OTHER.into(), vec![copy("1.0", "C:/geo.exe", Scope::User, Setup::Nsis)]);
    let launcher = fake.launcher();
    open(&fake, "C:/calc.exe", u64::MAX / 4);
    let updating = std::thread::spawn({
        let launcher = launcher.clone();
        move || launcher.update_all(Who::Person)
    });
    while view(&launcher, OTHER).status != snapshot::Status::Installed || view(&launcher, APP).work != Some(Step::Waiting) {
        std::thread::yield_now();
    }
    launcher.cancel(APP);
    let done = updating.join().unwrap();
    assert_eq!((&done[APP], &done[OTHER]), (&Err(Problem::Cancelled), &updated(false)));
}

#[test]
fn a_script_does_not_wait_for_an_administrator() {
    let fake = with(vec![copy("1.0", "C:/a.exe", Scope::Machine, Setup::Msi)]);
    let launcher = fake.launcher();
    assert_eq!(launcher.update_all(Who::Nobody)[APP], Err(Problem::NeedsAdmin));
    assert!(fake.log().is_empty());
    assert_eq!(launcher.update_all(Who::Person)[APP], updated(false));
}

#[test]
fn removes_every_installation_but_never_an_open_app() {
    let two = vec![copy("1.0", "C:/a.exe", Scope::User, Setup::Nsis), copy("1.0", "C:/b.exe", Scope::Machine, Setup::Msi)];
    let fake = with(two);
    let launcher = fake.launcher();
    open(&fake, "C:/b.exe", 5);
    assert_eq!(launcher.uninstall(APP), Err(Problem::Open));
    fake.pc().clock += Duration::from_secs(10);
    assert_eq!(launcher.uninstall(APP), Ok(Done::Removed));
    assert_eq!(fake.log(), ["uninstall C:/b.exe", "uninstall C:/a.exe"]);
    assert_eq!(launcher.uninstall(APP), Err(Problem::NotInstalled));
    assert!(view(&launcher, APP).last.is_some());
    // Ze staat er weer, buiten de launcher om: dan is dat oud nieuws.
    fake.pc().installed.insert(APP.into(), one());
    launcher.scan();
    assert!(view(&launcher, APP).last.is_none());
    // Zonder bekend programma is niet te zien of de app openstaat.
    let fake = with(vec![Installation { program: None, ..one().remove(0) }]);
    assert_eq!(fake.launcher().uninstall(APP), Err(Problem::CannotTell));
}

#[test]
fn asks_github_only_when_it_is_time() {
    let fake = with(one());
    let launcher = fake.launcher();
    launcher.open();
    launcher.tick();
    assert!(fake.log().is_empty());
    fake.pc().clock += Duration::from_secs(EVERY);
    launcher.tick();
    assert_eq!(fake.log().len(), 1);
    // Geen internet: wat bekend was blijft staan, en telt niet als gecontroleerd.
    let checked = launcher.snapshot().checked_at;
    fake.pc().releases.insert(APP.into(), Err(Problem::Offline));
    fake.pc().clock += Duration::from_secs(60);
    launcher.check_now();
    let snapshot = launcher.snapshot();
    assert_eq!((snapshot.checked_at, snapshot.problem), (checked, Some(Problem::Offline)));
    assert_eq!(view(&launcher, APP).status, snapshot::Status::UpdateAvailable);
}

#[test]
fn a_new_version_of_the_launcher_asks_again() {
    let folder = tempfile::tempdir().unwrap();
    let fake = with(one());
    let open = || {
        Launcher::with(Box::new(fake.clone()), Store(Some(folder.path().into())), || {}).open();
        fake.log().len()
    };
    assert_eq!((open(), open()), (1, 0));
    let path = folder.path().join("releases.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace(&format!("\"checkedBy\": \"{}\"", env!("CARGO_PKG_VERSION")), "\"checkedBy\": \"2026.1.0\"")).unwrap();
    assert_eq!((open(), open()), (1, 0));
}

#[test]
fn tells_about_an_update_once() {
    let fake = with(one());
    let launcher = fake.launcher();
    let own = catalog::launcher().id.clone();
    fake.pc().releases.insert(own, Ok(release("9999.0")));
    launcher.check_now();
    assert_eq!(launcher.news(), [("Open Calc Studio".to_string(), "2.0".to_string()), ("OpenAEC Installer".into(), "9999.0".into())]);
    assert!(launcher.news().is_empty());
    assert!(launcher.snapshot().launcher.ready);
    assert_eq!(launcher.update_self(&|| Ok(())), Ok(Next::Quit));
    // Wat vanzelf gaat, is geen melding waard; en wie geen meldingen wil, krijgt er geen.
    fake.pc().releases.insert(APP.into(), Ok(release("3.0")));
    launcher.check_now();
    launcher.set_settings(|s| s.automatic = true);
    assert!(launcher.news().is_empty());
    launcher.set_settings(|s| (s.automatic, s.notify) = (false, false));
    assert!(launcher.news().is_empty());
    launcher.set_settings(|s| s.notify = true);
    assert_eq!(launcher.news().len(), 1);
}

#[test]
fn writes_down_which_apps_may_leave_their_update_to_the_launcher() {
    let folder = tempfile::tempdir().unwrap();
    let fake = with(vec![one().remove(0), Installation { setup: Setup::Unknown, ..copy("1.0", "C:/portable.exe", Scope::User, Setup::Nsis) }]);
    let new = || Launcher::with(Box::new(fake.clone()), Store(Some(folder.path().into())), || {});
    let launcher = new();
    launcher.open();
    launcher.set_settings(|s| s.tray = true);
    let updates = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(folder.path().join("updates.json")).unwrap()).unwrap();
    let app = &updates()["apps"][APP];
    assert_eq!((&updates()["version"], &app["latest"], &app["checked_at"], &app["page_url"]), (&2.into(), &"2.0".into(), &1_000_000.into(), &"https://x".into()));
    assert_eq!(app["copies"], serde_json::json!(["C:/calc.exe"]));
    assert!(updates()["installer"].is_string() && updates()["checked"].is_string());
    // Een setup die de launcher weigert, kan hij ook niet voor de app installeren.
    fake.pc().download = Some(Problem::NotSigned);
    let _ = launcher.update(APP, Who::FromApp);
    assert!(updates()["apps"].as_object().unwrap().is_empty());
    // De draagbare versie blijft zoals ze is; de andere gaat gewoon door.
    fake.pc().download = None;
    fake.pc().releases.insert(APP.into(), Ok(release("3.0")));
    launcher.check_now();
    assert!(view(&launcher, APP).ready);
    assert!(matches!(launcher.update(APP, Who::Person), Ok(Done::Updated { .. })));
    let app = view(&launcher, APP);
    assert_eq!((app.status, app.ready, app.version), (snapshot::Status::UpdateAvailable, false, Some("1.0".into())));
    // Een volgende launcher weet alles nog.
    let next = new();
    assert!(next.settings().tray && next.snapshot().checked_at.is_some());
    assert_eq!(view(&next, APP).latest, Some("3.0".into()));
}

#[test]
fn tells_the_apps_how_to_look() {
    let folder = tempfile::tempdir().unwrap();
    let new = || Launcher::with(Box::new(with(one())), Store(Some(folder.path().into())), || {});
    let look = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(folder.path().join("look.json")).unwrap()).unwrap();
    // Van een versie die alleen de updates bewaarde.
    std::fs::write(folder.path().join("settings.json"), r#"{ "automatic": true, "notify": true, "tray": false }"#).unwrap();
    let launcher = new();
    launcher.scan();
    assert_eq!(look(), serde_json::json!({ "version": 1, "theme": "light", "textSize": "standard", "language": "auto" }));
    launcher.set_settings(|s| s.look.theme = "dark".into());
    assert_eq!(look()["theme"], "dark");
    let next = new().settings();
    assert_eq!((next.automatic, next.look.theme.as_str()), (true, "dark"));
}

#[test]
fn an_app_from_elsewhere_only_opens() {
    let theirs = Installation { version: None, ..copy("", "/bin/calc", Scope::User, Setup::Elsewhere) };
    let fake = with(vec![theirs]);
    let launcher = fake.launcher();
    let snapshot = launcher.snapshot();
    let app = snapshot.apps.iter().find(|a| a.id == APP).unwrap();
    assert_eq!((app.status, app.ready), (snapshot::Status::Installed, false));
    for refused in [launcher.install(APP, Who::Person), launcher.update(APP, Who::Person), launcher.uninstall(APP)] {
        assert_eq!(refused, Err(Problem::NotOurs));
    }
    launcher.start(APP).unwrap();
    assert_eq!(fake.log(), ["start /bin/calc"]);
}

#[test]
fn what_went_wrong_at_opening_goes_away_when_it_works() {
    let fake = with(one());
    let launcher = fake.launcher();
    fake.pc().start = Some(Problem::StoppedAtOnce);
    assert_eq!(launcher.start(APP), Err(Problem::StoppedAtOnce));
    assert!(matches!(view(&launcher, APP).last, Some(snapshot::Last::Problem(Problem::StoppedAtOnce))));
    launcher.start(APP).unwrap();
    assert!(view(&launcher, APP).last.is_none());
}
