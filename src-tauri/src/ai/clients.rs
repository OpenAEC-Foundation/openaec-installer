//! De verbinding in de instellingen van AI-programma's.
//!
//! Elk programma heeft een bestand met zijn MCP-servers; hoe zo'n regel eruitziet,
//! verschilt (`Shape`). Daarin komt één regel, "OpenAEC". De rest van het bestand, ook
//! commentaar, blijft zoals het was. Een bestand dat niet te begrijpen is, blijft
//! onaangeroerd, en een eigen "OpenAEC"-regel van de gebruiker ook.
//!
//! Een programma erbij is één regel in `known`.

use super::ARGUMENT;
use crate::folders;
use crate::problem::Problem;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use jsonc_parser::ParseOptions;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, Item, Table, TableLike};

pub const KEY: &str = "OpenAEC";

struct Client {
    id: &'static str,
    name: &'static str,
    /// Het instellingenbestand.
    config: PathBuf,
    /// Bestaat een van deze, dan is het programma hier in gebruik. De map van een programma
    /// zegt te weinig: wie skills installeert, maakt hem ook, en VS Code maakt die van Copilot.
    /// Dit is dus wat alleen het programma zelf maakt.
    traces: Vec<PathBuf>,
    /// Zo heet het op de opdrachtregel. Leeg als die naam ook van een ander kan zijn.
    commands: &'static [&'static str],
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
    /// TOML, met een tabel per server.
    Codex,
    /// TOML, met een lijst van servers.
    Vibe,
}

impl Shape {
    fn list(self) -> &'static str {
        match self {
            Self::Usual | Self::Copilot => "mcpServers",
            Self::VsCode => "servers",
            Self::OpenCode => "mcp",
            Self::Codex | Self::Vibe => "mcp_servers",
        }
    }

    fn entry(self, server: &str) -> Value {
        match self {
            Self::Usual | Self::Codex => json!({ "command": server, "args": [ARGUMENT] }),
            Self::Copilot => json!({ "type": "local", "command": server, "args": [ARGUMENT], "tools": ["*"] }),
            Self::VsCode => json!({ "type": "stdio", "command": server, "args": [ARGUMENT] }),
            Self::OpenCode => json!({ "type": "local", "command": [server, ARGUMENT] }),
            // Een losse tekst knipt Vibe op spaties.
            Self::Vibe => json!({ "name": KEY, "transport": "stdio", "command": [server], "args": [ARGUMENT] }),
        }
    }

    /// Is dit een regel die de launcher zelf schreef? Ook een oud pad telt, en wat een
    /// programma er zelf bij zet zonder dat het iets verandert.
    fn ours(self, entry: &Value) -> bool {
        let command = if matches!(self, Self::OpenCode | Self::Vibe) { &entry["command"][0] } else { &entry["command"] };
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
        match self {
            Self::Codex => Ok(toml(text)?.get(self.list()).and_then(|list| list.get(KEY)?.as_table_like()).map(from_toml)),
            Self::Vibe => find_vibe(&toml(text)?),
            _ => {
                let root = json(text)?;
                let Some(list) = root.object_value().and_then(|root| self.servers(&root)) else { return Ok(None) };
                Ok(list.get(KEY).and_then(|entry| entry.value()).and_then(|entry| entry.to_serde_value()))
            }
        }
    }

    /// De lijst met servers. OpenCode 2 mag ze ook een laag dieper zetten, in `mcp.servers`;
    /// staat die er, dan hoort OpenAEC daar.
    fn servers(self, root: &CstObject) -> Option<CstObject> {
        let list = root.object_value(self.list())?;
        let deeper = list.object_value("servers").filter(|servers| self == Self::OpenCode && servers.get("type").is_none());
        Some(deeper.unwrap_or(list))
    }

    /// Dit bestand met deze regel, of zonder.
    fn put(self, text: &[u8], server: Option<&str>) -> Result<Vec<u8>, ()> {
        match self {
            Self::Codex => put_codex(text, server),
            Self::Vibe => put_vibe(text, server),
            _ => {
                let file = json(text)?;
                let root = file.object_value_or_create().ok_or(())?;
                root.object_value_or_create(self.list()).ok_or(())?;
                let list = self.servers(&root).ok_or(())?;
                match (list.get(KEY), server) {
                    (Some(entry), Some(server)) => entry.set_value(input(&self.entry(server))),
                    (None, Some(server)) => drop(list.append(KEY, input(&self.entry(server)))),
                    (Some(entry), None) => entry.remove(),
                    (None, None) => {}
                }
                Ok(file.to_string().into_bytes())
            }
        }
    }
}
/// JSON zoals deze programma's het zelf ook lezen: met commentaar en komma's aan het eind.
fn json(text: &[u8]) -> Result<CstRootNode, ()> {
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    };
    CstRootNode::parse(std::str::from_utf8(text).map_err(drop)?, &options).map_err(drop)
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(value) => CstInputValue::Bool(*value),
        Value::Number(value) => CstInputValue::Number(value.to_string()),
        Value::String(value) => CstInputValue::String(value.clone()),
        Value::Array(list) => CstInputValue::Array(list.iter().map(input).collect()),
        Value::Object(list) => CstInputValue::Object(list.iter().map(|(key, value)| (key.clone(), input(value))).collect()),
    }
}

fn toml(text: &[u8]) -> Result<DocumentMut, ()> {
    std::str::from_utf8(text).map_err(drop)?.parse().map_err(drop)
}

/// Genoeg om te zien of de regel van ons is.
fn from_toml(entry: &dyn TableLike) -> Value {
    let read = |item: &Item| match item.as_array() {
        Some(list) => list.iter().map(|v| v.as_str().map_or(Value::Null, Value::from)).collect(),
        None => item.as_str().map_or(Value::Null, Value::from),
    };
    entry.iter().map(|(key, item)| (key.to_string(), read(item))).collect::<Map<_, _>>().into()
}

fn put_codex(text: &[u8], server: Option<&str>) -> Result<Vec<u8>, ()> {
    let mut file = toml(text)?;
    let list = file.entry(Shape::Codex.list()).or_insert_with(|| {
        let mut list = Table::new();
        list.set_implicit(true);
        list.into()
    });
    let list = list.as_table_like_mut().ok_or(())?;
    match server {
        Some(server) => {
            let mut entry = Table::new();
            entry["command"] = value(server);
            entry["args"] = value(Array::from_iter([ARGUMENT]));
            if !text.is_empty() {
                entry.decor_mut().set_prefix("\n");
            }
            list.insert(KEY, entry.into());
        }
        None => drop(list.remove(KEY)),
    }
    Ok(file.to_string().into_bytes())
}

fn is_openaec(entry: &dyn TableLike) -> bool {
    entry.get("name").and_then(Item::as_str) == Some(KEY)
}

fn find_vibe(file: &DocumentMut) -> Result<Option<Value>, ()> {
    match file.get(Shape::Vibe.list()) {
        None => Ok(None),
        Some(Item::ArrayOfTables(list)) => Ok(list.iter().find(|entry| is_openaec(*entry)).map(|entry| from_toml(entry))),
        Some(item) => Ok(item.as_array().ok_or(())?.iter().filter_map(|v| v.as_inline_table()).find(|entry| is_openaec(*entry)).map(|entry| from_toml(entry))),
    }
}

/// De servers staan er als `[[mcp_servers]]`, of als `mcp_servers = [{ … }]`.
fn put_vibe(text: &[u8], server: Option<&str>) -> Result<Vec<u8>, ()> {
    let key = Shape::Vibe.list();
    let mut file = toml(text)?;
    let entry = server.map(|server| {
        let mut entry = Table::new();
        entry["name"] = value(KEY);
        entry["transport"] = value("stdio");
        entry["command"] = value(Array::from_iter([server]));
        entry["args"] = value(Array::from_iter([ARGUMENT]));
        if !text.is_empty() {
            entry.decor_mut().set_prefix("\n");
        }
        entry
    });
    if file.get(key).and_then(Item::as_array).is_some_and(Array::is_empty) {
        file.remove(key);
    }
    match file.entry(key).or_insert_with(|| ArrayOfTables::new().into()) {
        Item::ArrayOfTables(list) => {
            list.retain(|entry| !is_openaec(entry));
            entry.map(|entry| list.push(entry));
        }
        item => {
            let list = item.as_array_mut().ok_or(())?;
            list.retain(|entry| !entry.as_inline_table().is_some_and(|entry| is_openaec(entry)));
            entry.map(|entry| list.push(entry.into_inline_table()));
        }
    }
    Ok(file.to_string().into_bytes())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientStatus {
    id: &'static str,
    name: &'static str,
    connected: bool,
}

fn environment(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn known() -> Vec<Client> {
    known_in(&environment)
}

fn known_in(var: &dyn Fn(&str) -> Option<PathBuf>) -> Vec<Client> {
    let var = |name: &str| var(name).filter(|p| p.is_absolute());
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
    let pi = var("PI_CODING_AGENT_DIR").unwrap_or_else(|| home.join(".pi/agent"));
    let vibe = var("VIBE_HOME").unwrap_or_else(|| home.join(".vibe"));
    let opencode = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")).join("opencode");
    let commented = opencode.join("opencode.jsonc");
    // Gemini CLI en zijn opvolger Antigravity delen deze map.
    let google = home.join(".gemini");
    let opencode_data = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")).join("opencode");
    let cursor = home.join(".cursor");
    let client = |id, name, config: PathBuf, traces: &[PathBuf], commands, shape| Client { id, name, config, traces: traces.into(), commands, shape };
    vec![
        client("claude-desktop", "Claude Desktop", desktop.join("claude_desktop_config.json"), &[desktop], &[], Shape::Usual),
        client("claude", "Claude Code", claude_config, &[claude.join("projects")], &["claude"], Shape::Usual),
        client("codex", "Codex", codex.join("config.toml"), &[codex.join("sessions"), codex.join("auth.json")], &["codex"], Shape::Codex),
        client("cursor", "Cursor", cursor.join("mcp.json"), &[config.join("Cursor/User"), cursor.join("cli-config.json")], &["cursor", "cursor-agent"], Shape::Usual),
        client("vscode", "VS Code", config.join("Code/User/mcp.json"), &[config.join("Code/User/globalStorage")], &[], Shape::VsCode),
        client("copilot", "Copilot CLI", copilot.join("mcp-config.json"), &[copilot.join("config.json"), copilot.join("session-store.db")], &["copilot"], Shape::Copilot),
        client("antigravity", "Antigravity", google.join("config/mcp_config.json"), &[google.join("antigravity"), google.join("antigravity-cli")], &["agy", "antigravity"], Shape::Usual),
        client("gemini", "Gemini CLI", google.join("settings.json"), &[google.join("settings.json")], &["gemini"], Shape::Usual),
        client("opencode", "OpenCode", if commented.is_file() { commented } else { opencode.join("opencode.json") }, &[opencode_data], &["opencode"], Shape::OpenCode),
        client("pi", "Pi", pi.join("mcp.json"), &[pi.join("settings.json"), pi.join("sessions")], &[], Shape::Usual),
        client("vibe", "Mistral Vibe", vibe.join("config.toml"), &[vibe.join("config.toml"), vibe.join("logs")], &["vibe"], Shape::Vibe),
        client("lm-studio", "LM Studio", home.join(".lmstudio/mcp.json"), &[home.join(".lmstudio")], &[], Shape::Usual),
    ]
}

pub fn ids() -> Vec<&'static str> {
    known().into_iter().map(|c| c.id).collect()
}

/// Het programma dat zo heet, zoals een agent zichzelf noemt: `Claude Code`, `gemini-cli`.
pub fn named(agent: &str) -> Option<(&'static str, &'static str)> {
    let plain = |name: &str| name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let wanted = plain(agent);
    let wanted = match wanted.as_str() {
        "agy" => "antigravity",
        other => other.strip_suffix("cli").unwrap_or(other),
    };
    known().iter().find(|c| [c.id, c.name].iter().any(|name| plain(name).trim_end_matches("cli") == wanted)).map(|c| (c.id, c.name))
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

/// Staat een van deze programma's in het zoekpad? Wie uit het menu gestart is, krijgt vooral
/// op macOS een kort zoekpad mee, dus ook de gewone plekken voor zulke programma's tellen.
fn has_command(names: &[&str], var: &dyn Fn(&str) -> Option<PathBuf>) -> bool {
    let mut folders: Vec<PathBuf> = var("PATH").iter().flat_map(std::env::split_paths).collect();
    if let (false, Some(home)) = (cfg!(windows), var("HOME")) {
        folders.extend([".local/bin", ".npm-global/bin", ".bun/bin"].map(|folder| home.join(folder)));
        folders.extend(["/usr/local/bin", "/opt/homebrew/bin"].map(PathBuf::from));
    }
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    folders.iter().any(|folder| names.iter().any(|name| endings.iter().any(|ending| folder.join(format!("{name}{ending}")).is_file())))
}

/// De AI-programma's op deze computer.
pub fn all() -> Vec<ClientStatus> {
    all_in(&environment)
}

fn all_in(var: &dyn Fn(&str) -> Option<PathBuf>) -> Vec<ClientStatus> {
    known_in(var)
        .iter()
        // Een verbinding blijft te zien, anders is ze ook niet weg te halen.
        .filter(|c| c.traces.iter().any(|trace| trace.exists()) || has_command(c.commands, var) || connected(c))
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

    #[test]
    fn only_programs_that_are_really_here() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        let var = |name: &str| match name {
            "HOME" | "USERPROFILE" => Some(home.to_path_buf()),
            "APPDATA" => Some(home.join("config")),
            "XDG_CONFIG_HOME" if cfg!(target_os = "linux") => Some(home.join("config")),
            "PATH" => Some(home.join("bin")),
            _ => None,
        };
        let config = if cfg!(target_os = "macos") { home.join("Library/Application Support") } else { home.join("config") };
        let found = || all_in(&var).iter().map(|c| c.id).filter(|id| ["cursor", "copilot", "antigravity", "vscode", "pi"].contains(id)).collect::<Vec<_>>();
        // Van installers van skills, en van VS Code.
        for made in [".cursor/skills", ".gemini/config/skills", ".gemini/skills", ".copilot/logs", ".copilot/session-state", ".pi/agent/skills"] {
            std::fs::create_dir_all(home.join(made)).unwrap();
        }
        std::fs::write(home.join(".copilot/mcp-config.json"), r#"{"mcpServers":{"other":{"command":"x"}}}"#).unwrap();
        assert_eq!(found(), Vec::<&str>::new());
        // Gebruikt, geïnstalleerd, en al verbonden.
        std::fs::create_dir_all(config.join("Code/User/globalStorage")).unwrap();
        std::fs::write(home.join(".pi/agent/settings.json"), "{}").unwrap();
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join(if cfg!(windows) { "bin/agy.exe" } else { "bin/agy" }), "").unwrap();
        let copilot = known_in(&var).into_iter().find(|c| c.id == "copilot").unwrap();
        change(&copilot.config, copilot.shape, Some(Path::new("/launcher"))).unwrap();
        assert_eq!(found(), ["vscode", "copilot", "antigravity", "pi"]);
    }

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
            (Shape::OpenCode, "{\n  // mijn servers\n  \"mcp\": {\n    \"servers\": {\n      \"x\": { \"type\": \"local\", \"command\": [\"y\"] }, // eigen\n    },\n  },\n}\n"),
            (Shape::Vibe, "active_model = \"x\" # kort\n\n[[mcp_servers]]\nname = \"y\"\ntransport = \"stdio\"\ncommand = \"y\"\n\n[tools.bash]\npermission = \"ask\"\n"),
            (Shape::Vibe, "mcp_servers = [{ name = \"y\", transport = \"stdio\", command = \"y\" }]\n"),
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
        for before in ["", "mcp_servers = []\n"] {
            let text = Shape::Vibe.put(before.as_bytes(), Some("/i")).unwrap();
            assert!(String::from_utf8(text).unwrap().ends_with("[[mcp_servers]]\nname = \"OpenAEC\"\ntransport = \"stdio\"\ncommand = [\"/i\"]\nargs = [\"--mcp\"]\n"));
        }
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
    fn knows_a_program_by_the_name_it_gives_itself() {
        let id = |name: &str| named(name).map(|(id, _)| id);
        for (name, wanted) in [("Claude Code", "claude"), ("claude", "claude"), ("gemini-cli", "gemini"), ("agy", "antigravity"), ("mistral-vibe", "vibe"), ("opencode", "opencode"), ("copilot", "copilot"), ("Pi", "pi")] {
            assert_eq!(id(name), Some(wanted), "{name}");
        }
        assert_eq!((id("cli"), id("something")), (None, None));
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
