//! De verbinding in de instellingen van AI-programma's.
//!
//! Elk programma heeft een bestand met zijn MCP-servers; hoe zo'n regel eruitziet,
//! verschilt (`Shape`). Daarin komt één regel, "OpenAEC". De rest van het bestand blijft
//! zoals het was. Een bestand dat niet te begrijpen is, bijvoorbeeld door commentaar in
//! JSON, blijft onaangeroerd, en een eigen "OpenAEC"-regel van de gebruiker ook.

use super::ARGUMENT;
use crate::folders;
use crate::problem::Problem;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const KEY: &str = "OpenAEC";

struct Client {
    id: &'static str,
    name: &'static str,
    /// Het instellingenbestand.
    config: PathBuf,
    /// Bestaat deze map, dan is het programma geïnstalleerd.
    home: PathBuf,
    shape: Shape,
}

/// Hoe een programma zijn MCP-servers opschrijft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Zoals bijna iedereen: `mcpServers`, met `command` en `args`.
    Usual,
    Copilot,
    VsCode,
    OpenCode,
    /// TOML.
    Codex,
}

impl Shape {
    fn list(self) -> &'static str {
        match self {
            Self::Usual | Self::Copilot => "mcpServers",
            Self::VsCode => "servers",
            Self::OpenCode => "mcp",
            Self::Codex => "mcp_servers",
        }
    }

    fn entry(self, server: &str) -> Value {
        match self {
            Self::Usual | Self::Codex => json!({ "command": server, "args": [ARGUMENT] }),
            Self::Copilot => json!({ "type": "local", "command": server, "args": [ARGUMENT], "tools": ["*"] }),
            Self::VsCode => json!({ "type": "stdio", "command": server, "args": [ARGUMENT] }),
            Self::OpenCode => json!({ "type": "local", "command": [server, ARGUMENT] }),
        }
    }

    /// Is dit een regel die de launcher zelf schreef? Ook een oud pad telt, en wat een
    /// programma er zelf bij zet zonder dat het iets verandert.
    fn ours(self, entry: &Value) -> bool {
        let command = if self == Self::OpenCode { &entry["command"][0] } else { &entry["command"] };
        let Some(command) = command.as_str() else { return false };
        let mut entry = entry.clone();
        if let (Self::Usual, Some(entry)) = (self, entry.as_object_mut()) {
            if entry.get("type") == Some(&json!("stdio")) {
                entry.shift_remove("type");
            }
            if entry.get("env") == Some(&json!({})) {
                entry.shift_remove("env");
            }
        }
        entry == self.entry(command)
    }

    /// De regel in dit bestand; `Err` als het niet te begrijpen is.
    fn find(self, text: &[u8]) -> Result<Option<Value>, ()> {
        if self == Self::Codex {
            let file = toml(text)?;
            return Ok(file.get(self.list()).and_then(|list| list.get(KEY)).map(from_toml));
        }
        Ok(json(text)?.get(self.list()).and_then(|list| list.get(KEY)).cloned())
    }

    /// Dit bestand met deze regel, of zonder.
    fn put(self, text: &[u8], server: Option<&str>) -> Result<Vec<u8>, ()> {
        if self == Self::Codex {
            let mut file = toml(text)?;
            let list = file.entry(self.list()).or_insert_with(|| {
                let mut list = toml_edit::Table::new();
                list.set_implicit(true);
                list.into()
            });
            let list = list.as_table_like_mut().ok_or(())?;
            match server {
                Some(server) => {
                    let mut entry = toml_edit::Table::new();
                    entry["command"] = toml_edit::value(server);
                    entry["args"] = toml_edit::value(toml_edit::Array::from_iter([ARGUMENT]));
                    if !text.is_empty() {
                        entry.decor_mut().set_prefix("\n");
                    }
                    list.insert(KEY, entry.into());
                }
                None => drop(list.remove(KEY)),
            }
            return Ok(file.to_string().into_bytes());
        }
        let mut root = json(text)?;
        let list = root.entry(self.list()).or_insert_with(|| json!({})).as_object_mut().ok_or(())?;
        match server {
            Some(server) => list.insert(KEY.into(), self.entry(server)),
            // Niet `remove`: die zet de laatste regel op deze plek.
            None => list.shift_remove(KEY),
        };
        serde_json::to_vec_pretty(&root).map_err(drop)
    }
}

fn json(text: &[u8]) -> Result<Map<String, Value>, ()> {
    if text.iter().all(u8::is_ascii_whitespace) {
        return Ok(Map::new());
    }
    serde_json::from_slice(text).map_err(drop)
}

fn toml(text: &[u8]) -> Result<toml_edit::DocumentMut, ()> {
    std::str::from_utf8(text).map_err(drop)?.parse().map_err(drop)
}

/// Genoeg om te zien of de regel van ons is.
fn from_toml(item: &toml_edit::Item) -> Value {
    let read = |item: &toml_edit::Item| match item.as_array() {
        Some(list) => list.iter().map(|v| v.as_str().map_or(Value::Null, Value::from)).collect(),
        None => item.as_str().map_or(Value::Null, Value::from),
    };
    item.as_table_like().map_or(Value::Null, |table| table.iter().map(|(key, item)| (key.to_string(), read(item))).collect::<Map<_, _>>().into())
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
    let config = if cfg!(windows) {
        var("APPDATA").unwrap_or_default()
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"))
    };
    let desktop = if cfg!(windows) { claude_desktop_windows(var("APPDATA"), var("LOCALAPPDATA")) } else { config.join("Claude") };
    // Een eigen map verplaatst ook `.claude.json`.
    let (claude, claude_config) = match var("CLAUDE_CONFIG_DIR") {
        Some(folder) => (folder.clone(), folder.join(".claude.json")),
        None => (home.join(".claude"), home.join(".claude.json")),
    };
    let codex = var("CODEX_HOME").unwrap_or_else(|| home.join(".codex"));
    let copilot = var("COPILOT_HOME").unwrap_or_else(|| home.join(".copilot"));
    let opencode = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")).join("opencode");
    let commented = opencode.join("opencode.jsonc");
    let client = |id, name, home: PathBuf, file: &str, shape| Client { id, name, config: home.join(file), home, shape };
    vec![
        client("claude-desktop", "Claude Desktop", desktop, "claude_desktop_config.json", Shape::Usual),
        Client { id: "claude", name: "Claude Code", config: claude_config, home: claude, shape: Shape::Usual },
        client("codex", "Codex", codex, "config.toml", Shape::Codex),
        client("cursor", "Cursor", home.join(".cursor"), "mcp.json", Shape::Usual),
        client("vscode", "VS Code", config.join("Code/User"), "mcp.json", Shape::VsCode),
        client("copilot", "Copilot CLI", copilot, "mcp-config.json", Shape::Copilot),
        client("gemini", "Gemini CLI", home.join(".gemini"), "settings.json", Shape::Usual),
        client("opencode", "OpenCode", opencode, if commented.is_file() { "opencode.jsonc" } else { "opencode.json" }, Shape::OpenCode),
        client("lm-studio", "LM Studio", home.join(".lmstudio"), "mcp.json", Shape::Usual),
    ]
}

pub fn ids() -> Vec<&'static str> {
    known().into_iter().map(|c| c.id).collect()
}

pub fn name(id: &str) -> Option<&'static str> {
    known().into_iter().find(|c| c.id == id).map(|c| c.name)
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

pub fn config_text(server: &Path) -> String {
    serde_json::to_string_pretty(&json!({ "mcpServers": { KEY: Shape::Usual.entry(&server.to_string_lossy()) } })).unwrap_or_default()
}

/// `None`: het bestand is er nog niet.
fn read(path: &Path) -> Result<Option<Vec<u8>>, Problem> {
    match std::fs::read(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Problem::unreadable(path, e)),
    }
}

/// Zet de regel (`Some`) of haal hem weg (`None`).
fn change(path: &Path, shape: Shape, server: Option<&Path>) -> Result<(), Problem> {
    let broken = |()| Problem::BrokenSettings { path: path.display().to_string() };
    let server = server.map(Path::to_string_lossy);
    // Het AI-programma kan hetzelfde bestand net wijzigen (Claude Code doet dat
    // vaak). Is het tussen lezen en schrijven veranderd, dan opnieuw.
    for _ in 0..5 {
        let before = read(path)?;
        let text = before.as_deref().unwrap_or_default();
        let current = shape.find(text).map_err(broken)?;
        if current.as_ref().is_some_and(|e| !shape.ours(e)) {
            return match server {
                Some(_) => Err(Problem::OwnEntry { path: path.display().to_string() }),
                None => Ok(()),
            };
        }
        if current == server.as_ref().map(|server| shape.entry(server)) {
            return Ok(());
        }
        let after = shape.put(text, server.as_deref()).map_err(broken)?;
        if read(path)? == before {
            return folders::write(path, &after);
        }
    }
    Err(Problem::unwritable(path, "another program keeps changing it"))
}

fn connected(client: &Client) -> bool {
    let entry = read(&client.config).ok().flatten().and_then(|text| client.shape.find(&text).ok()?);
    entry.is_some_and(|entry| client.shape.ours(&entry))
}

/// De AI-programma's op deze computer.
pub fn all() -> Vec<ClientStatus> {
    known()
        .iter()
        .filter(|c| c.home.is_dir())
        .map(|c| ClientStatus { id: c.id, name: c.name, connected: connected(c) })
        .collect()
}

pub fn connect(id: &str, on: bool, server: &Path) -> Result<(), Problem> {
    let client = known().into_iter().find(|c| c.id == id).ok_or_else(|| Problem::Failed { detail: format!("There is no AI program {id}.") })?;
    change(&client.config, client.shape, on.then_some(server))
}

/// Wijs bestaande verbindingen naar de plek waar de installer nu staat.
pub fn refresh(server: &Path) {
    for client in known().iter().filter(|c| connected(c)) {
        let _ = change(&client.config, client.shape, Some(server));
    }
}

/// Ook als er een niet lukt, gaan de andere eraf.
pub fn disconnect_all() -> Result<(), Problem> {
    let failed: Vec<Problem> = known().iter().filter(|c| connected(c)).filter_map(|c| change(&c.config, c.shape, None).err()).collect();
    failed.into_iter().next().map_or(Ok(()), Err)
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

    fn line(path: &Path) -> Value {
        Shape::Usual.find(&std::fs::read(path).unwrap()).unwrap().unwrap()
    }

    #[test]
    fn every_program_in_its_own_way() {
        for (shape, before) in [
            (Shape::Copilot, "{\n  \"mcpServers\": {\n    \"x\": {}\n  }\n}"),
            (Shape::VsCode, "{\n  \"servers\": {},\n  \"inputs\": []\n}"),
            (Shape::OpenCode, "{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"mcp\": {}\n}"),
            (Shape::Codex, "# mijn instellingen\nmodel = \"x\" # kort\n\n[mcp_servers.other]\ncommand = \"y\"\n\n[projects.\"/a\"]\ntrust_level = \"trusted\"\n"),
        ] {
            let (_dir, path) = file(before);
            change(&path, shape, Some(Path::new(r"C:\Open AEC\een.exe"))).unwrap();
            change(&path, shape, Some(Path::new(r"C:\Open AEC\twee.exe"))).unwrap();
            let entry = shape.find(&std::fs::read(&path).unwrap()).unwrap().unwrap();
            assert!(shape.ours(&entry) && entry.to_string().contains("twee.exe"), "{shape:?} {entry}");
            change(&path, shape, None).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "{shape:?}");
        }
        let text = Shape::Codex.put(b"", Some("/i")).unwrap();
        assert_eq!(String::from_utf8(text).unwrap(), "[mcp_servers.OpenAEC]\ncommand = \"/i\"\nargs = [\"--mcp\"]\n");
        // Zo schrijft `claude mcp add` hem.
        assert!(Shape::Usual.ours(&json!({ "type": "stdio", "command": "/i", "args": ["--mcp"], "env": {} })));
    }

    #[test]
    fn adds_and_removes_only_its_own_line() {
        let before = "{\n  \"z\": 1.1,\n  \"mcpServers\": {\n    \"other\": {\n      \"command\": \"x\"\n    },\n    \"last\": {}\n  },\n  \"a\": [\n    true\n  ]\n}";
        let (_dir, path) = file(before);
        change(&path, Shape::Usual, Some(Path::new("/opt/een"))).unwrap();
        assert_eq!(line(&path), json!({ "command": "/opt/een", "args": ["--mcp"] }));
        // Een nieuwe plek van de installer vervangt de oude.
        change(&path, Shape::Usual, Some(Path::new("/opt/twee"))).unwrap();
        assert_eq!(line(&path)["command"], "/opt/twee");
        change(&path, Shape::Usual, None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn makes_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new/mcp.json");
        change(&path, Shape::Usual, None).unwrap();
        assert!(!path.exists());
        change(&path, Shape::Usual, Some(Path::new("/i"))).unwrap();
        assert!(line(&path).is_object());
    }

    #[test]
    fn leaves_broken_files_and_own_entries_alone() {
        for text in ["{ not json", "[]", r#"{"mcpServers": []}"#, r#"{"mcpServers": {"OpenAEC": {"command": "mine", "args": ["--mcp"], "env": {"A": "b"}}}}"#] {
            let (_dir, path) = file(text);
            assert!(change(&path, Shape::Usual, Some(Path::new("/i"))).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        let own = r#"{"mcpServers": {"OpenAEC": {"command": "mine"}}}"#;
        let (_dir, path) = file(own);
        change(&path, Shape::Usual, None).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), own);
    }
}
