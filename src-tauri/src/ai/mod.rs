//! Eén AI-verbinding voor alle tools (openaec-installer#54).
//!
//! De gebruiker zet AI hier één keer aan. Een AI-programma (Claude, Cursor, …)
//! krijgt dan één MCP-server, "OpenAEC": deze installer zelf, gestart met
//! `--mcp`. Die server (`gateway.rs`) zoekt in de opdrachten van alle
//! geïnstalleerde tools (`commands.rs`) en geeft een opdracht door
//! aan de MCP-server van de tool (`apps.rs`). `clients.rs` zet de verbinding in de
//! instellingen van het AI-programma en haalt haar weer weg.
//!
//! Elke tool werkt ook zonder deze installer met AI en heeft dan zijn eigen
//! schakelaar. Is de installer er en heeft de gebruiker hier gekozen, dan telt die
//! keuze: `choice.rs` schrijft haar op waar elke tool haar leest.
//!
//! De keuzes staan in `ai.json` in de map van de installer. De server leest dat
//! bestand bij elke vraag opnieuw, dus uitzetten werkt meteen, en een tool die
//! net geïnstalleerd is hoort er meteen bij. Is het bestand stuk, dan mag een AI
//! nergens bij: er kan in gestaan hebben dat het niet mocht.

mod apps;
mod choice;
mod clients;
mod commands;
mod gateway;

use crate::catalog;
use crate::folders;
use crate::installed::Installed;
use crate::system::is_running;
use crate::version::{compare, older};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

pub use choice::announce;
pub use gateway::serve;

/// Zo start een AI-programma de server.
pub const ARGUMENT: &str = "--mcp";

/// Een geïnstalleerde tool, zoals de laatste scan hem vond.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub exe: PathBuf,
    /// Hoe de tool zichzelf noemt in zijn opdrachten en instellingen (`planner`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Zijn programma voor de opdrachtregel (`planner-cli`), als deze versie er een heeft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub enabled: bool,
    /// De gebruiker heeft hier zelf gekozen. Tot dan telt de keuze in elke tool:
    /// alleen het installeren van de installer zet daar niets uit.
    #[serde(default)]
    pub chosen: bool,
    /// Tools waar een AI niet bij mag.
    #[serde(default)]
    pub blocked: Vec<String>,
    #[serde(default)]
    pub apps: Vec<App>,
    /// Tools die net bijgewerkt of verwijderd worden. De server sluit wat hij
    /// ervan gestart heeft; anders wacht de installer op een app die de gebruiker
    /// nergens ziet openstaan.
    #[serde(default)]
    pub paused: Vec<String>,
}

impl Settings {
    fn path() -> Option<PathBuf> {
        folders::state().map(|d| d.join("ai.json"))
    }

    pub fn load() -> Result<Self, String> {
        Self::path().map_or_else(|| Ok(Self::default()), |p| Self::load_from(&p))
    }

    /// Ontbreekt het bestand of is het stuk, dan staat AI uit. Is het er wel maar
    /// nu niet te lezen, dan is dat een fout: anders zou de volgende wijziging de
    /// keuzes van de gebruiker wissen.
    fn load_from(path: &Path) -> Result<Self, String> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{} is niet te lezen ({e})", path.display())),
        }
    }

    fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("geen map voor de instellingen")?;
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        folders::write(&path, &json)
    }

    /// Wijzig de keuzes. Eén tegelijk: elke knop leest en schrijft hetzelfde bestand.
    fn change(change: impl FnOnce(&mut Self)) -> Result<Self, String> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let before = Self::load()?;
        let mut settings = before.clone();
        change(&mut settings);
        if settings != before {
            settings.save()?;
            choice::write(&settings)?;
        }
        Ok(settings)
    }

    /// De tools waar een AI nu bij mag.
    pub fn allowed(&self) -> impl Iterator<Item = &App> {
        self.apps.iter().filter(|a| self.enabled && !self.blocked.contains(&a.id))
    }
}

/// Wat het scherm "Verbinden met AI" toont.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Een snap is afgesloten van andere programma's: daar werkt AI niet.
    available: bool,
    enabled: bool,
    apps: Vec<AppStatus>,
    clients: Vec<clients::ClientStatus>,
    /// Om zelf in een ander AI-programma te plakken.
    config: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    id: String,
    allowed: bool,
    /// Kan een AI deze tool op dit systeem bereiken?
    supported: bool,
}

fn own_program() -> Result<PathBuf, String> {
    folders::own_program().map_err(|e| e.to_string())
}

fn status(settings: &Settings) -> Result<Status, String> {
    let server = own_program()?;
    Ok(Status {
        available: !std::env::var_os("SNAP").is_some_and(|snap| server.starts_with(snap)),
        enabled: settings.enabled,
        apps: settings
            .apps
            .iter()
            .map(|a| AppStatus { id: a.id.clone(), allowed: !settings.blocked.contains(&a.id), supported: apps::reach(a).is_some() })
            .collect(),
        clients: clients::all(),
        config: clients::config_text(&server),
    })
}

/// De apps die er nu staan, voor de server. De launcher hoort er zelf ook bij: een AI kan
/// er apps mee installeren en bijwerken.
pub fn set_apps(installed: &Installed) {
    // Een pauze van een vorige keer telt niet meer: toen is de launcher gestopt terwijl
    // hij een app bijwerkte.
    static START: Once = Once::new();
    let mut fresh = false;
    START.call_once(|| fresh = true);
    let mut apps: Vec<App> = catalog::apps().filter_map(|app| found(app, installed.get(&app.id)?)).collect();
    if let Ok(exe) = own_program() {
        let app = catalog::launcher();
        apps.insert(0, App { id: app.id.clone(), name: app.name.clone(), exe, key: Some("launcher".into()), cli: Some("launcher-cli".into()) });
    }
    let settings = Settings::change(|s| {
        s.apps = apps;
        if fresh {
            s.paused.clear();
        }
    });
    if fresh {
        choice::announce();
    }
    // De launcher kan nu ergens anders staan: de naam van een AppImage bevat de versie.
    if let (Ok(true), Ok(own)) = (settings.map(|s| s.enabled), own_program()) {
        clients::refresh(&own);
    }
}

/// De nieuwste installatie van een app. Vanaf een bepaalde versie heeft ze een eigen
/// programma voor de opdrachtregel.
fn found(app: &catalog::App, copies: &[crate::installed::Installation]) -> Option<App> {
    let version = |i: &crate::installed::Installation| i.version.clone().unwrap_or_default();
    let newest = copies.iter().filter(|i| i.program.is_some()).max_by(|a, b| compare(&version(a), &version(b)))?;
    let standard = app.commands.as_ref().filter(|c| !older(&version(newest), &c.since));
    Some(App { id: app.id.clone(), name: app.name.clone(), exe: newest.program.clone()?, key: standard.map(|c| c.key.clone()), cli: standard.map(|c| c.cli.clone()) })
}

/// Hoe AI nu is ingesteld.
#[tauri::command]
pub fn ai_status() -> Result<Status, String> {
    status(&Settings::load()?)
}

/// Zet AI aan of uit. Uit haalt ook de verbinding uit elk AI-programma.
#[tauri::command]
pub fn ai_enable(on: bool) -> Result<Status, String> {
    let settings = Settings::change(|s| {
        s.enabled = on;
        s.chosen = true;
    })?;
    if !on {
        clients::disconnect_all()?;
    }
    status(&settings)
}

#[tauri::command]
pub fn ai_allow_app(id: String, allowed: bool) -> Result<Status, String> {
    let settings = Settings::change(|s| {
        s.chosen = true;
        s.blocked.retain(|b| *b != id);
        if !allowed {
            s.blocked.push(id);
        }
    })?;
    status(&settings)
}

#[tauri::command]
pub fn ai_connect(client: String, on: bool) -> Result<Status, String> {
    let settings = Settings::load()?;
    if on && !settings.enabled {
        return Err("Zet AI eerst aan.".into());
    }
    clients::connect(&client, on, &own_program()?)?;
    status(&settings)
}

/// Zolang dit bestaat, gebruikt een AI de tool niet.
pub struct Pause(Option<String>);

impl Drop for Pause {
    fn drop(&mut self) {
        if let Some(id) = &self.0 {
            let _ = Settings::change(|s| s.paused.retain(|p| p != id));
        }
    }
}

impl Pause {
    /// Laat de pauze staan als dit programma stopt; de volgende start heft haar op.
    pub fn keep(mut self) {
        self.0 = None;
    }
}

/// Laat een AI de tool loslaten, zodat hij bij te werken of te verwijderen is.
/// Wacht kort tot het deel dat voor de AI draaide, gesloten is. Staat de app ook
/// gewoon open, dan blijft hij dat.
pub fn pause(id: &str, programs: &[PathBuf]) -> Pause {
    let settings = Settings::load().ok().filter(|s| s.enabled);
    let Some(settings) = settings.filter(|_| Settings::change(|s| s.paused.push(id.into())).is_ok()) else { return Pause(None) };
    let helpers = settings.apps.iter().filter(|a| a.id == id).filter_map(apps::helper);
    let programs: Vec<PathBuf> = programs.iter().cloned().chain(helpers).collect();
    let until = Instant::now() + 2 * gateway::WATCH + Duration::from_secs(3);
    while Instant::now() < until && programs.iter().any(|p| is_running(p)) {
        std::thread::sleep(Duration::from_millis(200));
    }
    Pause(Some(id.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str) -> App {
        App { id: id.into(), name: id.into(), exe: "/x".into(), key: None, cli: None }
    }

    #[test]
    fn off_or_blocked_means_no_access() {
        let mut settings = Settings { enabled: true, blocked: vec!["b".into()], apps: vec![app("a"), app("b")], ..Settings::default() };
        assert_eq!(settings.allowed().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["a"]);
        settings.enabled = false;
        assert_eq!(settings.allowed().count(), 0);
    }

    #[test]
    fn a_broken_file_gives_no_access() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai.json");
        assert!(!Settings::load_from(&path).unwrap().enabled);
        std::fs::write(&path, br#"{"enabled": true, "blocked": ["#).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), Settings::default());
        // Niet te lezen (hier: een map) is geen leeg bestand.
        assert!(Settings::load_from(dir.path()).is_err());
    }
}
