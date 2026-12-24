//! De kern van de launcher: welke apps er zijn, welke versies, en installeren,
//! bijwerken, openen en verwijderen.
//!
//! Het scherm, de opdrachtregel en een AI gebruiken allemaal deze ene kern, via de
//! opdrachten in `commands.rs`. Het scherm rekent zelf niets uit: het toont een
//! `Snapshot`, en krijgt een seintje als er een nieuwe is.
//!
//! Alles hier wacht gewoon tot het klaar is. Wie dat niet wil, roept het aan vanaf een
//! eigen thread.

mod snapshot;
mod store;
mod world;

#[cfg(test)]
mod tests;

pub use snapshot::{Done, Snapshot, Step};
pub use store::{Settings, Store};
pub use world::{Computer, Next, World};

use crate::catalog::{self, App};
use crate::download::Download;
use crate::installed::{Installation, Installed};
use crate::problem::Problem;
use crate::release::{File, Release};
use crate::setup::Setup;
use crate::version::{compare, older};
use crate::folders;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use store::{untold, Known, Versions};

/// Zo lang telt een controle als vers als iemand de launcher opent.
const FRESH: u64 = 60 * 60;
/// Zo vaak kijkt een launcher die openblijft. Een app laat het bijwerken aan hem over
/// zolang de controle hooguit een dag oud is.
const EVERY: u64 = 6 * 60 * 60;
/// Zo vaak kijkt hij of een app al dicht is, of er al ruimte is.
const POLL: Duration = Duration::from_millis(500);
/// Zo lang krijgt een uninstaller om zichzelf uit het register te halen.
const REMOVING: Duration = Duration::from_secs(120);
/// Zo lang krijgt een app die zelf om een update vroeg, om dicht te gaan.
const CLOSING: Duration = Duration::from_secs(60);
/// Zo vaak ziet het scherm een stap van een download.
const SHOW: Duration = Duration::from_millis(100);

/// Wie om de update vroeg. Dat bepaalt wat er gebeurt als de app openstaat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    /// Iemand bij de launcher: wacht tot de app dicht is, en open haar daarna weer.
    Person,
    /// Iemand die in de app zelf op Bijwerken klikte. De app sluit zich dan, dus ze gaat
    /// daarna altijd weer open, ook als het niet lukt.
    FromApp,
    /// Niemand die meekijkt: een script, een AI of de klok. Alleen als de app dicht is.
    Nobody,
}

struct Work {
    step: Step,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct State {
    /// `None` tot er een keer gekeken is.
    installed: Option<Installed>,
    versions: Versions,
    settings: Settings,
    checking: bool,
    /// Hoeveel controles er klaar zijn.
    rounds: u64,
    /// Waarom de laatste controle van een app niet lukte.
    unreachable: BTreeMap<String, Problem>,
    work: BTreeMap<String, Work>,
    /// Hoe de laatste opdracht voor een app afliep.
    last: BTreeMap<String, Result<Done, Problem>>,
    /// Wat vanzelf bijwerken al probeerde: (app, versie). Mislukt het, dan niet elke
    /// tien minuten opnieuw.
    tried: BTreeSet<(String, String)>,
}

impl State {
    fn copies(&self, id: &str) -> &[Installation] {
        self.installed.as_ref().and_then(|i| i.get(id)).map_or(&[], Vec::as_slice)
    }

    fn release(&self, id: &str) -> Option<&Release> {
        self.versions.apps.get(id).map(|known| &known.release)
    }

    fn outdated(&self, id: &str) -> Vec<&Installation> {
        let Some(release) = self.release(id) else { return Vec::new() };
        self.copies(id).iter().filter(|i| i.version.as_ref().is_some_and(|v| older(v, &release.version))).collect()
    }

    /// De oude installaties waar de release een passende setup voor heeft. Een andere, zoals
    /// een draagbare versie, blijft zoals ze is en houdt de rest niet tegen.
    fn updatable(&self, id: &str) -> Vec<(&Installation, &File)> {
        let Some(release) = self.release(id) else { return Vec::new() };
        self.outdated(id).into_iter().filter_map(|i| Some((i, release.matching(i.setup, i.scope)?))).collect()
    }

    /// Heeft Bijwerken nu zin?
    fn update_ready(&self, id: &str) -> bool {
        !self.versions.refuses(id) && !self.updatable(id).is_empty()
    }

    /// Kan deze update zonder dat iemand iets hoeft te doen of toe te staan?
    fn can_update_itself(&self, app: &App) -> bool {
        self.update_ready(&app.id) && self.updatable(&app.id).iter().all(|(i, _)| world::without_questions(app, i) && i.program.is_some())
    }

    fn own_update(&self) -> Option<&Release> {
        self.release(&catalog::launcher().id).filter(|r| older(env!("CARGO_PKG_VERSION"), &r.version))
    }
}

pub struct Launcher {
    world: Box<dyn World>,
    store: Store,
    state: Mutex<State>,
    changed: Box<dyn Fn() + Send + Sync>,
    /// Eén controle tegelijk.
    checking: Mutex<()>,
    /// Eén download tegelijk: vijf naast elkaar zijn samen niet sneller.
    downloading: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Launcher {
    /// De launcher op deze computer. `changed` krijgt een seintje bij elke verandering.
    pub fn new(changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self::with(Box::new(Computer), Store(folders::state()), changed)
    }

    fn with(world: Box<dyn World>, store: Store, changed: impl Fn() + Send + Sync + 'static) -> Self {
        let state = State { versions: store.read("releases.json"), settings: store.read("settings.json"), ..State::default() };
        Self { world, store, state: Mutex::new(state), changed: Box::new(changed), checking: Mutex::default(), downloading: Mutex::default() }
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut lock(&self.state));
        (self.changed)();
        result
    }

    // Kijken

    pub fn snapshot(&self) -> Snapshot {
        Snapshot::of(&lock(&self.state), self.world.own_setup())
    }

    /// Kijk welke apps er staan.
    pub fn scan(&self) {
        let installed = self.world.installed();
        let same = lock(&self.state).installed.as_ref() == Some(&installed);
        if !same {
            self.world.tell_ai(&installed);
            self.change(|s| s.installed = Some(installed));
        }
        self.tell_apps();
    }

    /// Haal de nieuwste versies op, als de vorige keer ouder is dan `age` seconden.
    pub fn check(&self, age: u64) {
        let before = lock(&self.state).rounds;
        let _one = lock(&self.checking);
        let now = self.world.now();
        {
            let state = lock(&self.state);
            // Terwijl deze wachtte, was een ander al klaar.
            if state.rounds != before || state.versions.checked_at.is_some_and(|at| now.saturating_sub(at) < age) {
                return;
            }
        }
        self.change(|s| s.checking = true);
        let apps: Vec<&App> = catalog::apps().chain([catalog::launcher()]).collect();
        let found = self.world.releases(&apps);
        self.change(|s| {
            s.checking = false;
            s.rounds += 1;
            s.unreachable.clear();
            for (id, release) in found {
                match release {
                    Ok(release) => {
                        s.versions.checked_at = Some(now);
                        s.versions.apps.insert(id, Known { release, checked_at: now });
                    }
                    // Wat al bekend was, blijft staan.
                    Err(problem) => {
                        s.unreachable.insert(id, problem);
                    }
                }
            }
            self.store.write("releases.json", &s.versions);
        });
        self.tell_apps();
    }

    /// Wat er moet gebeuren als iemand de launcher opent.
    pub fn open(&self) {
        self.scan();
        self.check(FRESH);
    }

    /// Kijk nu, ook als dat net nog gebeurde.
    pub fn check_now(&self) {
        self.scan();
        self.check(0);
    }

    /// Af en toe, zolang de launcher aanstaat.
    pub fn tick(&self) {
        self.scan();
        self.check(EVERY);
        self.update_quietly();
    }

    /// Schrijf op welke apps hun update aan de launcher mogen overlaten.
    fn tell_apps(&self) {
        let state = lock(&self.state);
        if state.installed.is_some() {
            self.store.write_updates(&state, folders::own_program().ok().as_deref(), self.world.now());
        }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.state).settings.clone()
    }

    pub fn set_settings(&self, change: impl FnOnce(&mut Settings)) -> Settings {
        self.change(|s| {
            change(&mut s.settings);
            self.store.write("settings.json", &s.settings);
            s.settings.clone()
        })
    }

    /// De updates waar de gebruiker nog niets van weet, als naam en versie. Ze gelden
    /// daarna als gemeld. Wat vanzelf bijgewerkt wordt, is geen melding waard.
    pub fn news(&self) -> Vec<(String, String)> {
        let mut state = lock(&self.state);
        if !state.settings.notify {
            return Vec::new();
        }
        let ready = catalog::apps()
            .filter(|app| state.update_ready(&app.id) && !(state.settings.automatic && state.can_update_itself(app)))
            .filter_map(|app| Some((app.id.clone(), state.release(&app.id)?.version.clone())))
            .chain(state.own_update().map(|r| (catalog::launcher().id.clone(), r.version.clone())))
            .collect();
        let news = untold(ready, &state.versions.told);
        if !news.is_empty() {
            state.versions.told.extend(news.iter().cloned());
            self.store.write("releases.json", &state.versions);
        }
        let name = |id: &str| catalog::app(id).unwrap_or(catalog::launcher()).name.clone();
        news.into_iter().map(|(id, version)| (name(&id), version)).collect()
    }

    // Doen

    /// Doe iets met een app: laat zien dat er iets loopt, en onthoud hoe het afliep.
    fn work(&self, app: &App, step: Step, act: impl FnOnce(&Job) -> Result<Done, Problem>) -> Result<Done, Problem> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.change(|s| {
            if s.work.contains_key(&app.id) {
                return Err(Problem::Busy);
            }
            s.last.remove(&app.id);
            s.work.insert(app.id.clone(), Work { step, cancel: cancel.clone() });
            Ok(())
        })?;
        let result = self.world.claim(app).and_then(|_claim| act(&Job { launcher: self, app, cancel }));
        self.scan();
        self.change(|s| {
            s.work.remove(&app.id);
            s.last.insert(app.id.clone(), result.clone());
        });
        result
    }

    /// Installeer een app, of werk haar bij als ze er al staat.
    pub fn install(&self, id: &str, who: Who) -> Result<Done, Problem> {
        let app = known(id)?;
        self.scan();
        if !lock(&self.state).copies(id).is_empty() {
            return self.update(id, who);
        }
        self.work(app, Step::Queued, |job| {
            let release = job.release(false)?;
            let file = release.files.first().ok_or(Problem::NothingForSystem)?;
            let setup = job.download(file)?;
            job.step(Step::Installing);
            let restart = self.world.install(app, &setup.file, None)?;
            Ok(Done::Installed { version: release.version, restart })
        })
    }

    /// Werk elke oude installatie van een app bij, met de soort setup waarmee ze erop kwam.
    pub fn update(&self, id: &str, who: Who) -> Result<Done, Problem> {
        let app = known(id)?;
        let result = self.work(app, Step::Queued, |job| {
            self.scan();
            match job.update(who)? {
                Done::Updated { version, reopened: true, restart } => Ok(Done::Updated { version, reopened: self.reopen(id), restart }),
                done => Ok(done),
            }
        });
        // De app sloot zich hiervoor, of doet dat zo. Laat niemand zonder zitten.
        if who == Who::FromApp && !matches!(result, Ok(Done::Updated { .. })) {
            let mut waited = if result == Err(Problem::Cancelled) { CLOSING } else { Duration::ZERO };
            let open = || self.newest_program(id).is_some_and(|p| self.world.is_running(&p));
            while open() && waited < CLOSING {
                self.world.sleep(POLL);
                waited += POLL;
            }
            self.reopen(id);
        }
        result
    }

    /// Werk alles bij. Apps die dicht zijn hoeven niet te wachten op een die openstaat.
    pub fn update_all(&self, who: Who) -> BTreeMap<String, Result<Done, Problem>> {
        let apps: Vec<&App> = {
            let state = lock(&self.state);
            catalog::apps().filter(|app| state.update_ready(&app.id)).collect()
        };
        std::thread::scope(|scope| {
            let updating: Vec<_> = apps.iter().map(|app| (app, scope.spawn(|| self.update(&app.id, who)))).collect();
            updating.into_iter().filter_map(|(app, done)| Some((app.id.clone(), done.join().ok()?))).collect()
        })
    }

    /// Vanzelf, als de gebruiker dat wil: elke versie één keer, en alleen wat kan zonder
    /// dat iemand iets merkt.
    fn update_quietly(&self) {
        let next = || {
            let state = lock(&self.state);
            let app = catalog::apps().find(|app| {
                let version = state.release(&app.id).map(|r| r.version.clone()).unwrap_or_default();
                state.can_update_itself(app) && !state.work.contains_key(&app.id) && !state.tried.contains(&(app.id.clone(), version))
            });
            app.filter(|_| state.settings.automatic).and_then(|app| Some((app.id.clone(), state.release(&app.id)?.version.clone())))
        };
        let mut open = Vec::new();
        while let Some((id, version)) = next() {
            lock(&self.state).tried.insert((id.clone(), version.clone()));
            if matches!(self.update(&id, Who::Nobody), Err(Problem::Open | Problem::Busy)) {
                // Dat de app openstond, is geen nieuws. De volgende keer weer.
                self.change(|s| s.last.remove(&id));
                open.push((id, version));
            }
        }
        lock(&self.state).tried.retain(|t| !open.contains(t));
    }

    /// Verwijder elke installatie van een app. Bestanden en instellingen blijven staan.
    pub fn uninstall(&self, id: &str) -> Result<Done, Problem> {
        let app = known(id)?;
        self.work(app, Step::Removing, |job| {
            self.scan();
            let copies = job.copies();
            if copies.is_empty() {
                return Err(Problem::NotInstalled);
            }
            // Windows let bij een MSI zelf op of de app openstaat; een andere uninstaller
            // laat dan half werk achter.
            if copies.iter().any(|i| i.program.is_none() && i.setup != Setup::Msi) {
                return Err(Problem::CannotTell);
            }
            let programs: Vec<PathBuf> = copies.iter().filter_map(|i| i.program.clone()).collect();
            let _away = self.world.keep_ai_away(app, &programs);
            if programs.iter().any(|p| self.world.is_running(p)) {
                return Err(Problem::Open);
            }
            copies.iter().try_for_each(|copy| job.remove(copy))?;
            Ok(Done::Removed)
        })
    }

    pub fn start(&self, id: &str) -> Result<(), Problem> {
        known(id)?;
        self.scan();
        let started = if lock(&self.state).copies(id).is_empty() {
            Err(Problem::NotInstalled)
        } else {
            self.newest_program(id).ok_or(Problem::ProgramGone).and_then(|program| self.world.start(&program))
        };
        if let Err(problem) = &started {
            self.change(|s| s.last.insert(id.into(), Err(problem.clone())));
        }
        started
    }

    /// Stop met wachten of downloaden. Een setup die al loopt, maakt zijn werk af.
    pub fn cancel(&self, id: &str) {
        if let Some(work) = lock(&self.state).work.get(id) {
            work.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// De gebruiker heeft gelezen hoe het afliep.
    pub fn dismiss(&self, id: &str) {
        self.change(|s| {
            s.last.remove(id);
        });
    }

    /// Werk de launcher zelf bij. Wie dit aanroept, sluit of herstart hem daarna.
    pub fn update_self(&self) -> Result<Next, Problem> {
        let app = catalog::launcher();
        let mut next = None;
        self.work(app, Step::Queued, |job| {
            let (setup, scope) = self.world.own_setup().ok_or(Problem::ManagedElsewhere)?;
            let release = job.release(false)?;
            let file = release.matching(setup, scope).ok_or(Problem::NoMatchingSetup)?;
            let download = job.download(file)?;
            job.step(Step::Installing);
            next = Some(self.world.replace_self(setup, download)?);
            Ok(Done::Updated { version: release.version, reopened: false, restart: false })
        })?;
        next.ok_or(Problem::Cancelled)
    }

    fn newest_program(&self, id: &str) -> Option<PathBuf> {
        let state = lock(&self.state);
        let version = |i: &&Installation| i.version.clone().unwrap_or_default();
        state.copies(id).iter().filter(|i| i.program.is_some()).max_by(|a, b| compare(&version(a), &version(b)))?.program.clone()
    }

    fn reopen(&self, id: &str) -> bool {
        self.newest_program(id).is_some_and(|program| self.world.is_running(&program) || self.world.start(&program).is_ok())
    }
}

fn known(id: &str) -> Result<&'static App, Problem> {
    catalog::app(id).ok_or_else(|| Problem::UnknownApp { id: id.into() })
}

/// Een lopende opdracht voor één app.
struct Job<'a> {
    launcher: &'a Launcher,
    app: &'a App,
    cancel: Arc<AtomicBool>,
}

impl Job<'_> {
    fn step(&self, step: Step) {
        self.launcher.change(|s| {
            if let Some(work) = s.work.get_mut(&self.app.id) {
                work.step = step;
            }
        });
    }

    fn go_on(&self) -> Result<(), Problem> {
        if self.cancel.load(Ordering::Relaxed) { Err(Problem::Cancelled) } else { Ok(()) }
    }

    fn copies(&self) -> Vec<Installation> {
        lock(&self.launcher.state).copies(&self.app.id).to_vec()
    }

    /// De nieuwste release; met `now` vers van GitHub.
    fn release(&self, now: bool) -> Result<Release, Problem> {
        let launcher = self.launcher;
        let known = || lock(&launcher.state).release(&self.app.id).cloned();
        if let (false, Some(release)) = (now, known()) {
            return Ok(release);
        }
        let id = &self.app.id;
        match launcher.world.releases(&[self.app]).remove(id).unwrap_or(Err(Problem::Offline)) {
            Ok(release) => {
                let at = launcher.world.now();
                launcher.change(|s| {
                    s.versions.apps.insert(id.clone(), Known { release: release.clone(), checked_at: at });
                    launcher.store.write("releases.json", &s.versions);
                });
                Ok(release)
            }
            Err(problem) => known().ok_or(problem),
        }
    }

    fn download(&self, file: &File) -> Result<Download, Problem> {
        let _turn = loop {
            self.go_on()?;
            match self.launcher.downloading.try_lock() {
                Ok(turn) => break turn,
                Err(std::sync::TryLockError::Poisoned(turn)) => break turn.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => self.launcher.world.sleep(POLL),
            }
        };
        let mut shown: Option<Instant> = None;
        let result = self.launcher.world.download(self.app, file, &mut |received, total| {
            if shown.is_none_or(|at| at.elapsed() >= SHOW) {
                shown = Some(Instant::now());
                self.step(Step::Downloading { received, total });
            }
            !self.cancel.load(Ordering::Relaxed)
        });
        if matches!(result, Err(Problem::NotSigned | Problem::BadSignature { .. })) {
            self.launcher.change(|s| {
                if let Some(version) = s.release(&self.app.id).map(|r| r.version.clone()) {
                    s.versions.refused.insert(self.app.id.clone(), version);
                    self.launcher.store.write("releases.json", &s.versions);
                }
            });
        }
        result
    }

    fn update(&self, who: Who) -> Result<Done, Problem> {
        if self.copies().is_empty() {
            return Err(Problem::NotInstalled);
        }
        // De app zag een update, dus kijk vers: de launcher kan een oudere versie kennen.
        let release = self.release(who == Who::FromApp)?;
        let (plan, outdated) = {
            let state = lock(&self.launcher.state);
            let plan: Vec<(Installation, File)> = state.updatable(&self.app.id).into_iter().map(|(i, f)| (i.clone(), f.clone())).collect();
            (plan, !state.outdated(&self.app.id).is_empty())
        };
        if plan.is_empty() {
            return if outdated { Err(Problem::NoMatchingSetup) } else { Ok(Done::Current { version: release.version }) };
        }
        let (mut restart, mut reopen) = (false, false);
        let mut downloaded: Option<(&File, Download)> = None;
        for (installation, file) in &plan {
            if who == Who::Nobody {
                self.must_be_closed(installation)?;
            }
            if downloaded.as_ref().is_none_or(|(before, _)| *before != file) {
                downloaded = Some((file, self.download(file)?));
            }
            let Some((_, setup)) = &downloaded else { continue };
            reopen |= self.update_one(installation, setup, who, &mut restart)?;
        }
        self.launcher.scan();
        self.remove_old_name(&release.version);
        Ok(Done::Updated { version: release.version, reopened: reopen || who == Who::FromApp, restart })
    }

    fn must_be_closed(&self, installation: &Installation) -> Result<(), Problem> {
        let program = installation.program.as_ref().ok_or(Problem::CannotTell)?;
        if self.launcher.world.is_running(program) { Err(Problem::Open) } else { Ok(()) }
    }

    /// Geeft terug of de app openstond, en dus weer open moet.
    fn update_one(&self, installation: &Installation, setup: &Download, who: Who, restart: &mut bool) -> Result<bool, Problem> {
        let world = &self.launcher.world;
        let programs = installation.program.as_slice();
        let _away = world.keep_ai_away(self.app, programs);
        if who == Who::Nobody {
            // Ze kan tijdens het downloaden geopend zijn.
            self.must_be_closed(installation)?;
        }
        // Een AppImage kan vervangen worden terwijl ze openstaat: de open app houdt het
        // oude bestand vast. Een app die zelf om de update vroeg, sluit zich.
        let may_stay = installation.setup == Setup::AppImage && who == Who::Person;
        let mut was_open = false;
        if !may_stay {
            while programs.iter().any(|p| world.is_running(p)) {
                self.go_on()?;
                if !was_open {
                    was_open = true;
                    self.step(Step::Waiting);
                }
                world.sleep(POLL);
            }
        }
        self.go_on()?;
        self.step(Step::Installing);
        *restart |= world.install(self.app, &setup.file, Some(installation))?;
        Ok(was_open)
    }

    /// De app heette eerst anders, en de nieuwe staat nu naast de oude: dan kan de oude
    /// weg. Lukt dat niet, dan is de update nog steeds gelukt.
    fn remove_old_name(&self, version: &str) {
        let copies = self.copies();
        let renamed = copies.iter().any(|i| i.old_name.is_none() && i.version.as_ref().is_some_and(|v| !older(v, version)));
        for old in copies.iter().filter(|i| renamed && i.old_name.is_some()) {
            let _ = self.remove(old);
        }
    }

    /// Een uninstaller gaat verder in een kopie van zichzelf en is dan al terug voordat
    /// hij klaar is. Klaar is hij als de app niet meer gevonden wordt.
    fn remove(&self, installation: &Installation) -> Result<(), Problem> {
        let world = &self.launcher.world;
        world.uninstall(self.app, installation)?;
        let mut waited = Duration::ZERO;
        while world.installed().get(&self.app.id).is_some_and(|copies| copies.contains(installation)) {
            if waited >= REMOVING {
                return Err(Problem::StillRemoving);
            }
            world.sleep(POLL);
            waited += POLL;
        }
        Ok(())
    }
}
