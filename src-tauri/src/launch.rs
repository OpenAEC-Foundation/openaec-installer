//! Opstartopdrachten en statusbestand (OpenAEC-Blueprint#33).
//!
//! - `--update <id>` opent de installer, werkt die tool meteen bij en opent haar
//!   daarna weer. Een app doet dit alleen als iemand daar op Bijwerken klikt.
//! - `--check` kijkt zonder venster of er updates zijn, schrijft het
//!   statusbestand en sluit af. Apps doen dit niet meer uit zichzelf: een oudere
//!   installer opende dan bij elke start zijn venster.
//! - Er draait maar één installer tegelijk. Een tweede start geeft zijn opdracht
//!   door aan de eerste (via `opdracht.json`), en die komt dan naar voren.
//! - Na elke controle schrijft de installer `updates.json`: per tool de nieuwste
//!   versie, wanneer dat gecontroleerd is, en welke kopieën hij kan bijwerken.
//!   Alleen een app die daar zelf bij staat, met een controle van de laatste dag,
//!   laat het bijwerken aan de installer over; anders werkt zij zichzelf bij.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;

/// Wat de installer bij het starten moet doen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    /// Deze tool meteen bijwerken (catalogus-id, zoals `open-calc-studio`).
    pub update: Option<String>,
    /// Alleen controleren, statusbestand schrijven en afsluiten.
    pub check: bool,
    /// Het venster van de installer die al draait tonen: iemand startte hem nog eens.
    #[serde(default)]
    pub show: bool,
}

impl LaunchRequest {
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut request = Self::default();
        let mut args = args.into_iter().skip(1).peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--update" => request.update = args.next_if(|id| !id.starts_with("--")),
                "--check" => request.check = true,
                _ => {}
            }
        }
        request
    }

    pub fn is_empty(&self) -> bool {
        self.update.is_none() && !self.check && !self.show
    }
}

/// De opdracht van deze start, één keer op te halen door de frontend.
static STARTUP: Mutex<Option<LaunchRequest>> = Mutex::new(None);

pub fn set_startup(request: LaunchRequest) {
    *STARTUP.lock().unwrap_or_else(|e| e.into_inner()) = Some(request);
}

/// De map van de installer: `%LOCALAPPDATA%\OpenAEC\installer` op Windows,
/// dezelfde plek als waar `openaec_ui::design::update::status_path` zoekt.
pub fn state_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("OpenAEC"))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/OpenAEC"))
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .map(|d| d.join("openaec"))
    };
    base.map(|b| b.join("installer"))
}

fn forwarded_path() -> Option<PathBuf> {
    state_dir().map(|d| d.join("opdracht.json"))
}

/// De opdracht van deze start (eenmalig), anders een doorgegeven opdracht van
/// een tweede start.
pub fn take() -> Option<LaunchRequest> {
    if let Some(request) = STARTUP.lock().unwrap_or_else(|e| e.into_inner()).take() {
        if !request.is_empty() {
            return Some(request);
        }
    }
    let path = forwarded_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    serde_json::from_str::<LaunchRequest>(&text).ok().filter(|r| !r.is_empty())
}

/// Wacht er een doorgegeven opdracht?
pub fn waiting() -> bool {
    forwarded_path().is_some_and(|p| p.is_file())
}

/// Geef een opdracht door aan de installer die al draait. Een start zonder
/// opdracht wil het venster zien.
fn forward(request: &LaunchRequest) {
    let request = LaunchRequest { show: !request.check, ..request.clone() };
    if let Some(path) = forwarded_path() {
        if let Ok(json) = serde_json::to_vec(&request) {
            let _ = crate::ai::write_atomic(&path, &json);
        }
    }
}

/// Eén regel in het statusbestand.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppStatus {
    pub latest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    /// Wanneer deze versie voor het laatst echt is opgehaald, in seconden sinds
    /// 1970. Een mislukte controle maakt een oude versie dus niet weer vers.
    pub checked_at: u64,
    /// De programma's die de installer kan bijwerken. Een andere kopie, zoals een
    /// draagbare of een .deb, werkt zichzelf bij.
    pub copies: Vec<String>,
}

/// Versie 1 had geen `checked_at` en `copies`; apps slaan die over.
const STATUS_VERSION: u32 = 2;

#[derive(Debug, Serialize)]
struct StatusFile<'a> {
    version: u32,
    checked: String,
    installer: Option<PathBuf>,
    apps: &'a BTreeMap<String, AppStatus>,
}

/// Schrijf `updates.json` (via een tijdelijk bestand, zodat een app nooit een
/// half bestand leest).
pub fn write_status(apps: &BTreeMap<String, AppStatus>) -> Result<PathBuf, String> {
    let path = state_dir().ok_or("geen map voor de status")?.join("updates.json");
    let file = StatusFile { version: STATUS_VERSION, checked: rfc3339(SystemTime::now()), installer: crate::ai::server_command().ok(), apps };
    let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    crate::ai::write_atomic(&path, &json)?;
    Ok(path)
}

/// Tijd als `2026-10-29T18:00:00Z`.
fn rfc3339(time: SystemTime) -> String {
    let secs = time.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Burgerlijke datum uit dagen sinds 1970 (Howard Hinnant).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Eén installer tegelijk (Windows). Draait er al een, dan geeft deze start zijn
/// opdracht door, haalt het bestaande venster naar voren en geeft `false`.
#[cfg(windows)]
pub fn claim_single_instance(request: &LaunchRequest) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};

    let name: Vec<u16> = "Local\\OpenAEC-Installer\0".encode_utf16().collect();
    // De mutex blijft bestaan tot het proces stopt; bewust niet gesloten.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() || unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return true;
    }
    forward(request);
    // De titel van het venster (tauri.conf.json). Alleen wie nu de voorgrond heeft,
    // mag een ander venster naar voren halen; daarom gebeurt dat hier.
    if request.check {
        return false;
    }
    let title: Vec<u16> = "OpenAEC Installer\0".encode_utf16().collect();
    let window = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if !window.is_null() {
        unsafe {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
    }
    false
}

/// Het slot van de enige installer (Linux en Mac); het systeem laat het los zodra
/// dit programma stopt.
#[cfg(not(windows))]
static LOCK: Mutex<Option<std::fs::File>> = Mutex::new(None);

/// Eén installer tegelijk. Lukt het slot niet door iets anders dan een tweede
/// installer, dan start hij gewoon.
#[cfg(not(windows))]
pub fn claim_single_instance(request: &LaunchRequest) -> bool {
    let Some(dir) = state_dir() else { return true };
    let _ = std::fs::create_dir_all(&dir);
    let Ok(file) = std::fs::File::create(dir.join("installer.lock")) else { return true };
    if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
        forward(request);
        return false;
    }
    *LOCK.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
    true
}

/// Start de installer opnieuw, na het vervangen van de eigen AppImage.
pub fn restart(app: &tauri::AppHandle) -> ! {
    #[cfg(not(windows))]
    LOCK.lock().unwrap_or_else(|e| e.into_inner()).take();
    tauri::process::restart(&app.env())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> LaunchRequest {
        LaunchRequest::from_args(std::iter::once("installer").chain(list.iter().copied()).map(String::from))
    }

    #[test]
    fn reads_the_arguments() {
        assert_eq!(args(&[]), LaunchRequest::default());
        assert_eq!(args(&["--update", "open-calc-studio"]).update.as_deref(), Some("open-calc-studio"));
        assert!(args(&["--check"]).check);
        assert_eq!(args(&["--update"]).update, None);
        assert_eq!(args(&["--update", "--check"]), LaunchRequest { check: true, ..LaunchRequest::default() });
    }

    #[test]
    fn a_plain_second_start_wants_the_window() {
        assert!(args(&[]).is_empty());
        assert!(!LaunchRequest { show: true, ..LaunchRequest::default() }.is_empty());
        // Een opdracht van een oudere installer kent `show` niet.
        assert!(serde_json::from_str::<LaunchRequest>(r#"{"update":null,"check":true}"#).unwrap().check);
    }

    #[test]
    fn writes_utc_times() {
        assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(UNIX_EPOCH + std::time::Duration::from_secs(1_793_286_000)), "2026-10-29T15:00:00Z");
    }

    #[test]
    fn status_matches_the_library_contract() {
        let mut apps = BTreeMap::new();
        apps.insert("open-calc-studio".to_string(), AppStatus { latest: "2026.44.1".into(), page_url: Some("https://github.com/x".into()), checked_at: 1_793_286_000, copies: vec!["C:/calc.exe".into()] });
        let json = serde_json::to_value(StatusFile { version: STATUS_VERSION, checked: "2026-10-29T15:00:00Z".into(), installer: Some(PathBuf::from("C:/i.exe")), apps: &apps }).unwrap();
        assert_eq!(json["apps"]["open-calc-studio"]["latest"], "2026.44.1");
        assert_eq!(json["apps"]["open-calc-studio"]["page_url"], "https://github.com/x");
        assert_eq!((&json["version"], &json["apps"]["open-calc-studio"]["checked_at"]), (&2.into(), &1_793_286_000_u64.into()));
        assert_eq!(json["apps"]["open-calc-studio"]["copies"][0], "C:/calc.exe");
        assert!(json["installer"].is_string() && json["checked"].is_string());
    }
}
