//! De verbinding in de instellingen van AI-programma's.
//!
//! Elk programma heeft een JSON-bestand met `mcpServers`. Daarin komt één regel,
//! "OpenAEC". De rest van het bestand blijft zoals het was. Een bestand dat geen
//! geldige JSON is, blijft onaangeroerd, en een eigen "OpenAEC"-regel van de
//! gebruiker ook.

use super::ARGUMENT;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

const KEY: &str = "OpenAEC";

struct Client {
    id: &'static str,
    name: &'static str,
    /// Het instellingenbestand.
    config: PathBuf,
    /// Bestaat deze map, dan is het programma geïnstalleerd.
    home: PathBuf,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientStatus {
    id: &'static str,
    name: &'static str,
    connected: bool,
}

fn known() -> Vec<Client> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let Some(home) = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else {
        return Vec::new();
    };
    let desktop = if cfg!(windows) {
        claude_desktop_windows(var("APPDATA"), var("LOCALAPPDATA"))
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Claude")
    } else {
        var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")).join("Claude")
    };
    vec![
        Client { id: "claude-desktop", name: "Claude Desktop", config: desktop.join("claude_desktop_config.json"), home: desktop },
        Client { id: "claude-code", name: "Claude Code", config: home.join(".claude.json"), home: home.join(".claude") },
        Client { id: "cursor", name: "Cursor", config: home.join(".cursor/mcp.json"), home: home.join(".cursor") },
        Client { id: "lm-studio", name: "LM Studio", config: home.join(".lmstudio/mcp.json"), home: home.join(".lmstudio") },
    ]
}

/// De gewone installatie van Claude Desktop bewaart zijn instellingen in
/// `%APPDATA%\Claude`; nieuwere versies in `%LOCALAPPDATA%\Claude-Data\<naam>`, en
/// die uit de Microsoft Store in de map van het pakket.
fn claude_desktop_windows(roaming: Option<PathBuf>, local: Option<PathBuf>) -> PathBuf {
    let folders = |dir: PathBuf| -> Vec<PathBuf> {
        std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
    };
    let classic = roaming.unwrap_or_default().join("Claude");
    let Some(local) = local else { return classic };
    let newest = folders(local.join("Claude-Data")).into_iter().max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
    if let Some(dir) = newest {
        return dir;
    }
    if classic.is_dir() {
        return classic;
    }
    folders(local.join("Packages"))
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Claude_")))
        .map(|p| p.join("LocalCache").join("Roaming").join("Claude"))
        .find(|p| p.is_dir())
        .unwrap_or(classic)
}

/// Het programma dat een AI moet starten. In een AppImage is dat het bestand zelf:
/// het pad van het draaiende programma verdwijnt zodra de installer sluit.
pub fn server_command() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("eigen pad: {e}"))?;
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    Ok(server_path(exe, var("APPIMAGE").filter(|p| p.is_file()), var("APPDIR")))
}

/// APPIMAGE telt alleen als dit programma uit die AppImage komt: een app die de
/// installer start, geeft zijn eigen APPIMAGE door.
fn server_path(exe: PathBuf, appimage: Option<PathBuf>, appdir: Option<PathBuf>) -> PathBuf {
    match (appimage, appdir) {
        (Some(appimage), Some(appdir)) if exe.starts_with(&appdir) => appimage,
        _ => exe,
    }
}

fn entry(server: &Path) -> Value {
    json!({ "command": server.to_string_lossy(), "args": [ARGUMENT] })
}

pub fn config_text(server: &Path) -> String {
    serde_json::to_string_pretty(&json!({ "mcpServers": { KEY: entry(server) } })).unwrap_or_default()
}

/// Is dit een regel die de installer zelf schreef? Ook een oud pad telt.
fn ours(entry: &Value) -> bool {
    entry.as_object().is_some_and(|e| e.get("args") == Some(&json!([ARGUMENT])) && e.keys().all(|k| k == "command" || k == "args"))
}

fn read(path: &Path) -> Result<Map<String, Value>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("{} is niet te lezen ({e})", path.display())),
    };
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(root)) => Ok(root),
        _ => Err(format!("{} is geen geldige JSON; er is niets aan gewijzigd", path.display())),
    }
}

/// Zet de regel (`Some`) of haal hem weg (`None`).
fn change(path: &Path, server: Option<&Path>) -> Result<(), String> {
    // Het AI-programma kan hetzelfde bestand net wijzigen (Claude Code doet dat
    // vaak). Is het tussen lezen en schrijven veranderd, dan opnieuw.
    for _ in 0..5 {
        let before = std::fs::read(path).ok();
        let mut root = read(path)?;
        let current = root.get("mcpServers").and_then(|s| s.get(KEY));
        if current.is_some_and(|e| !ours(e)) {
            return match server {
                Some(_) => Err(format!("{} heeft al een eigen regel \"{KEY}\"; er is niets aan gewijzigd", path.display())),
                None => Ok(()),
            };
        }
        if current == server.map(entry).as_ref() {
            return Ok(());
        }
        let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
        let Value::Object(servers) = servers else {
            return Err(format!("mcpServers in {} is geen lijst; er is niets aan gewijzigd", path.display()));
        };
        match server {
            Some(server) => servers.insert(KEY.into(), entry(server)),
            // Niet `remove`: die zet de laatste regel op deze plek.
            None => servers.shift_remove(KEY),
        };
        let text = serde_json::to_vec_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
        if std::fs::read(path).ok() == before {
            return write_atomic(path, &text);
        }
    }
    Err(format!("{} wordt steeds gewijzigd; probeer het opnieuw", path.display()))
}

/// Schrijf via een tijdelijk bestand in dezelfde map, zodat er nooit een half
/// bestand staat. Rechten blijven gelijk en een koppeling (symlink) blijft staan.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let fail = |e: std::io::Error| format!("{} is niet te schrijven ({e})", path.display());
    let dir = path.parent().ok_or("ongeldig pad")?;
    std::fs::create_dir_all(dir).map_err(fail)?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(fail)?;
    file.write_all(bytes).map_err(fail)?;
    if let Ok(meta) = std::fs::metadata(&path) {
        file.as_file().set_permissions(meta.permissions()).map_err(fail)?;
    }
    file.persist(&path).map_err(|e| fail(e.error))?;
    Ok(())
}

fn connected(client: &Client) -> bool {
    read(&client.config).is_ok_and(|root| root.get("mcpServers").and_then(|s| s.get(KEY)).is_some_and(ours))
}

/// De AI-programma's op deze computer.
pub fn all() -> Vec<ClientStatus> {
    known()
        .iter()
        .filter(|c| c.home.is_dir())
        .map(|c| ClientStatus { id: c.id, name: c.name, connected: connected(c) })
        .collect()
}

pub fn connect(id: &str, on: bool, server: &Path) -> Result<(), String> {
    let client = known().into_iter().find(|c| c.id == id).ok_or("Onbekend AI-programma.")?;
    change(&client.config, on.then_some(server))
}

/// Wijs bestaande verbindingen naar de plek waar de installer nu staat.
pub fn refresh(server: &Path) {
    for client in known().iter().filter(|c| connected(c)) {
        let _ = change(&client.config, Some(server));
    }
}

pub fn disconnect_all() -> Result<(), String> {
    let failed: Vec<String> = known().iter().filter(|c| connected(c)).filter_map(|c| change(&c.config, None).err()).collect();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    #[test]
    fn adds_and_removes_only_its_own_line() {
        let before = "{\n  \"z\": 1.1,\n  \"mcpServers\": {\n    \"other\": {\n      \"command\": \"x\"\n    },\n    \"last\": {}\n  },\n  \"a\": [\n    true\n  ]\n}";
        let (_dir, path) = file(before);
        change(&path, Some(Path::new("/opt/een"))).unwrap();
        let root = read(&path).unwrap();
        assert_eq!(root["mcpServers"][KEY], json!({ "command": "/opt/een", "args": ["--mcp"] }));
        // Een nieuwe plek van de installer vervangt de oude.
        change(&path, Some(Path::new("/opt/twee"))).unwrap();
        assert_eq!(read(&path).unwrap()["mcpServers"][KEY]["command"], "/opt/twee");
        change(&path, None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn only_trusts_its_own_appimage() {
        let path = |exe: &str| server_path(exe.into(), Some("/apps/x.AppImage".into()), Some("/tmp/.mount_x".into()));
        assert_eq!(path("/tmp/.mount_x/usr/bin/openaec-installer"), Path::new("/apps/x.AppImage"));
        assert_eq!(path("/usr/bin/openaec-installer"), Path::new("/usr/bin/openaec-installer"));
    }

    #[test]
    fn makes_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/mcp.json");
        change(&path, None).unwrap();
        assert!(!path.exists());
        change(&path, Some(Path::new("/i"))).unwrap();
        assert!(read(&path).unwrap()["mcpServers"][KEY].is_object());
    }

    #[test]
    fn leaves_broken_files_and_own_entries_alone() {
        for text in ["{ not json", "[]", r#"{"mcpServers": []}"#, r#"{"mcpServers": {"OpenAEC": {"command": "mine", "args": ["--mcp"], "env": {"A": "b"}}}}"#] {
            let (_dir, path) = file(text);
            assert!(change(&path, Some(Path::new("/i"))).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        let own = r#"{"mcpServers": {"OpenAEC": {"command": "mine"}}}"#;
        let (_dir, path) = file(own);
        change(&path, None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), own);
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions_and_links() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, path) = file("{}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        change(&link, Some(Path::new("/i"))).unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(read(&path).unwrap().contains_key("mcpServers"));
    }
}
