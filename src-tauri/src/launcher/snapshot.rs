//! Wat er nu te zien is: alles wat het scherm toont, en wat `apps.list` teruggeeft.

use super::{State, Settings};
use crate::catalog::{self, App};
use crate::installed::Installation;
use crate::problem::Problem;
use crate::setup::{Scope, Setup};
use crate::version::compare;
use serde::Serialize;

/// Hoe ver een opdracht is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum Step {
    /// Een andere app gaat voor.
    Queued,
    Downloading { received: u64, total: Option<u64> },
    /// Tot de gebruiker de app sluit.
    Waiting,
    Installing,
    Removing,
}

/// Hoe een opdracht afliep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "done", rename_all = "camelCase")]
pub enum Done {
    /// `restart`: Windows moet eerst opnieuw opstarten.
    Installed { version: String, restart: bool },
    Updated { version: String, reopened: bool, restart: bool },
    /// Er viel niets bij te werken.
    Current { version: String },
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    NotInstalled,
    Installed,
    UpdateAvailable,
    /// Geïnstalleerd, maar de nieuwste versie is niet bekend.
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Er is een keer gekeken welke apps er staan.
    pub ready: bool,
    pub checking: bool,
    /// In seconden sinds 1970.
    pub checked_at: Option<u64>,
    /// Waarom de laatste controle niets opleverde.
    pub problem: Option<Problem>,
    /// Op volwassenheid.
    pub apps: Vec<View>,
    /// De launcher zelf.
    pub launcher: View,
    pub settings: Settings,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: String,
    pub name: String,
    pub status: Status,
    /// De geïnstalleerde versie; bij meer installaties de oudste.
    pub version: Option<String>,
    pub latest: Option<String>,
    /// De grootte van de download in bytes.
    pub size: Option<u64>,
    pub page_url: Option<String>,
    /// Wanneer de nieuwste versie uitkwam.
    pub published_at: Option<String>,
    /// De nieuwste versie is niet te vertrouwen: geen goede handtekening. De launcher
    /// installeert haar niet.
    pub refused: bool,
    /// De release heeft een setup waarmee installeren of bijwerken nu kan.
    pub ready: bool,
    /// Elke installatie, als er een is.
    pub copies: Vec<Installation>,
    /// Waarom de nieuwste versie niet op te halen was.
    pub problem: Option<Problem>,
    /// Er loopt iets.
    pub work: Option<Step>,
    /// Hoe de laatste opdracht afliep.
    pub last: Option<Last>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Last {
    Done(Done),
    Problem(Problem),
}

impl Snapshot {
    pub(super) fn of(state: &State, own: Option<(Setup, Scope)>) -> Self {
        let apps: Vec<View> = catalog::apps().map(|app| View::of(state, app)).collect();
        let nothing = !state.unreachable.is_empty() && state.unreachable.len() > catalog::apps().count();
        Self {
            ready: state.installed.is_some(),
            checking: state.checking,
            checked_at: state.versions.checked_at,
            problem: state.unreachable.values().find(|p| **p != Problem::NoReleases).filter(|_| nothing).cloned(),
            launcher: launcher(state, own),
            settings: state.settings.clone(),
            apps,
        }
    }

    /// Voor hoeveel apps er een update klaarstaat.
    pub fn updates(&self) -> usize {
        self.apps.iter().filter(|a| a.status == Status::UpdateAvailable && a.ready).count()
    }
}

impl View {
    fn of(state: &State, app: &App) -> Self {
        let (copies, updatable, release) = (state.copies(&app.id), state.updatable(&app.id), state.release(&app.id));
        let version = copies.iter().filter_map(|i| i.version.clone()).min_by(|a, b| compare(a, b));
        let status = match (copies.is_empty(), release.is_some() && version.is_some()) {
            (true, _) => Status::NotInstalled,
            _ if copies.iter().all(|i| i.setup == Setup::Elsewhere) => Status::Installed,
            (_, false) => Status::Unknown,
            _ if state.outdated(&app.id).is_empty() => Status::Installed,
            _ => Status::UpdateAvailable,
        };
        let file = match status {
            Status::NotInstalled => release.and_then(|r| r.files.first()),
            _ => updatable.first().map(|(_, file)| *file),
        };
        let mut view = Self::bare(state, app, status);
        view.ready = file.is_some() && !state.versions.refuses(&app.id);
        view.size = file.and_then(|f| f.size);
        view.version = version;
        view.copies = copies.to_vec();
        view
    }

    fn bare(state: &State, app: &App, status: Status) -> Self {
        let release = state.release(&app.id);
        Self {
            id: app.id.clone(),
            name: app.name.clone(),
            status,
            version: None,
            latest: release.map(|r| r.version.clone()),
            size: None,
            page_url: release.and_then(|r| r.page_url.clone()),
            published_at: release.and_then(|r| r.published_at.clone()),
            refused: state.versions.refuses(&app.id),
            ready: false,
            copies: Vec::new(),
            problem: state.unreachable.get(&app.id).filter(|_| release.is_none()).cloned(),
            work: state.work.get(&app.id).map(|w| w.step.clone()),
            last: state.last.get(&app.id).cloned().map(|last| last.map_or_else(Last::Problem, Last::Done)),
        }
    }
}

fn launcher(state: &State, own: Option<(Setup, Scope)>) -> View {
    let app = catalog::launcher();
    let release = state.release(&app.id);
    let status = match (state.own_update(), release) {
        (Some(_), _) => Status::UpdateAvailable,
        (None, Some(_)) => Status::Installed,
        (None, None) => Status::Unknown,
    };
    let file = own.zip(release).and_then(|((setup, scope), release)| release.matching(setup, scope));
    let mut view = View::bare(state, app, status);
    view.version = Some(env!("CARGO_PKG_VERSION").into());
    view.size = file.and_then(|f| f.size);
    view.ready = file.is_some();
    if own.is_none() {
        view.problem = Some(Problem::ManagedElsewhere);
    }
    view
}
