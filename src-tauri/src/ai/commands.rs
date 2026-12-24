//! Wat elke app kan: zijn lijst met opdrachten.
//!
//! De server zoekt in de opdrachten van alle apps tegelijk. Hij bewaart de lijst
//! van elke app daarom per geïnstalleerde versie, zodat zoeken geen app opent.
//! Een app die zich aan de afspraak van de Blueprint houdt (docs/opdrachten.md),
//! geeft zijn lijst zonder venster. Van een andere app komt de lijst uit zijn
//! eigen MCP-server; elke tool daarvan is hier één opdracht.

use super::apps::Connection;
use super::App;
use openaec_command::rank::{rank, Entry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// Zoveel tekst geeft een zoekvraag hoogstens terug: alles blijft in de context
/// van de AI staan.
const ROOM: usize = 12_000;
/// Zo lang is de korte uitleg van een opdracht.
const SHORT: usize = 160;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    #[serde(default)]
    pub description: String,
    /// De parameters als JSON Schema.
    #[serde(default)]
    pub params: Value,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_app: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Commands {
    /// Bij welke versie van de app de lijst hoort.
    stamp: String,
    /// De tool van de app die opdrachten uitvoert (`planner_command_run`). Zonder
    /// is elke opdracht zelf een tool.
    pub runner: Option<String>,
    pub list: Vec<Command>,
}

impl Commands {
    pub fn find(&self, id: &str) -> Option<&Command> {
        self.list.iter().find(|c| c.id == id)
    }

    /// Hoort de lijst bij de versie die er nu staat?
    pub fn fits(&self, app: &App) -> bool {
        stamp(app).is_some_and(|s| s == self.stamp)
    }

    /// De bewaarde lijst, als die bij de geïnstalleerde versie hoort.
    pub fn load(path: &Path, app: &App) -> Option<Self> {
        let kept: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        kept.fits(app).then_some(kept)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        Ok(crate::folders::write(path, &serde_json::to_vec(self).map_err(|e| e.to_string())?)?)
    }

    /// De lijst die `<app>-cli commands --json` geeft.
    pub fn from_cli(app: &App, text: &[u8]) -> Option<Self> {
        let mut value: Value = serde_json::from_slice(text).ok()?;
        let list = if value.is_array() { value.take() } else { value["commands"].take() };
        let list: Vec<Command> = serde_json::from_value(list).ok()?;
        let runner = format!("{}_command_run", value["app"].as_str().or(app.key.as_deref())?);
        (!list.is_empty()).then(|| Self { stamp: stamp(app).unwrap_or_default(), runner: Some(runner), list })
    }

    /// De lijst uit de MCP-server van de app.
    pub fn read(app: &App, connection: &mut Connection) -> Result<Self, String> {
        let tools = connection.tools()?;
        let name = |t: &Value| t["name"].as_str().unwrap_or("").to_string();
        let runner = tools.iter().map(name).find(|n| n.ends_with("_command_run"));
        let finder = runner.as_ref().map(|r| format!("{}_command_search", r.trim_end_matches("_command_run"))).filter(|f| tools.iter().any(|t| name(t) == *f));
        let list = match &finder {
            Some(finder) => ask_all(|arguments| connection.call(finder, &arguments).map(content))?,
            None => tools
                .iter()
                .map(|t| Command {
                    id: name(t),
                    description: t["description"].as_str().unwrap_or("").into(),
                    params: t["inputSchema"].clone(),
                    needs_app: false,
                    keywords: Vec::new(),
                })
                .collect(),
        };
        Ok(Self { stamp: stamp(app).unwrap_or_default(), runner: finder.and(runner), list })
    }
}

/// Een andere versie van de app is een ander bestand.
fn stamp(app: &App) -> Option<String> {
    let file = std::fs::metadata(&app.exe).ok()?;
    let changed = file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}|{}|{changed}|{}", app.exe.display(), file.len(), env!("CARGO_PKG_VERSION")))
}

/// De uitkomst van een tool als JSON.
fn content(result: Value) -> Value {
    if result["structuredContent"].is_object() {
        return result["structuredContent"].clone();
    }
    result["content"][0]["text"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default()
}

/// Vraag een app met twee tools om al zijn opdrachten. Hij geeft ze niet allemaal
/// tegelijk: eerst de namen, dan zoeken tot elke naam zijn uitleg heeft.
fn ask_all(mut ask: impl FnMut(Value) -> Result<Value, String>) -> Result<Vec<Command>, String> {
    let names: Vec<String> = serde_json::from_value(ask(json!({}))?["names"].take()).map_err(|_| "The app did not list its commands.")?;
    let mut known: std::collections::HashMap<String, Command> = std::collections::HashMap::new();
    // Elke naam heeft een punt, dus dit geeft er zoveel als de app in één keer wil geven.
    // De laatste daarvan kunnen zonder parameters zijn; die vraagt hij nog eens op naam.
    for name in std::iter::once(".").chain(names.iter().map(String::as_str)) {
        if known.get(name).is_some_and(|c| !c.params.is_null()) {
            continue;
        }
        let found: Vec<Command> = serde_json::from_value(ask(json!({ "search": name, "max": 1000 }))?["commands"].take()).unwrap_or_default();
        for command in found {
            if !command.params.is_null() || !known.contains_key(&command.id) {
                known.insert(command.id.clone(), command);
            }
        }
    }
    let bare = |id: String| Command { id, description: String::new(), params: Value::Null, needs_app: false, keywords: Vec::new() };
    Ok(names.into_iter().map(|id| known.remove(&id).unwrap_or_else(|| bare(id))).collect())
}

/// De eerste zin, voor een opdracht die niet helemaal past.
fn short(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").split(". ").next().unwrap_or("");
    if first.chars().count() <= SHORT { first.into() } else { first.chars().take(SHORT - 1).chain(['…']).collect() }
}

/// `task` van `task.add`, en `draw` van `draw_line`.
fn group(id: &str) -> &str {
    id.split(['.', '_']).next().unwrap_or(id)
}

/// Zoek in de opdrachten van deze apps, de beste eerst. Wat past komt met
/// parameters; van de rest alleen naam en eerste zin.
pub fn find(apps: &[(&str, &Commands)], words: &str, max: usize) -> Value {
    let all: Vec<(&str, &Command)> = apps.iter().flat_map(|(app, commands)| commands.list.iter().map(move |c| (*app, c))).collect();
    let groups = || {
        apps.iter()
            .map(|(app, commands)| {
                let mut names: Vec<&str> = commands.list.iter().map(|c| group(&c.id)).collect();
                names.sort_unstable();
                names.dedup();
                ((*app).to_string(), json!(names))
            })
            .collect::<serde_json::Map<_, _>>()
    };
    if words.trim().is_empty() {
        return match apps {
            [(app, commands)] => json!({ "app": app, "names": commands.list.iter().map(|c| &c.id).collect::<Vec<_>>() }),
            _ => json!({ "groups": groups() }),
        };
    }
    let entries: Vec<Entry> = all.iter().map(|(_, c)| Entry { id: &c.id, description: &c.description, keywords: &c.keywords }).collect();
    let mut found: Vec<usize> = rank(&entries, words).into_iter().map(|(i, _)| i).collect();
    // De precieze naam staat altijd vooraan.
    found.sort_by_key(|i| all[*i].1.id != words.trim());
    if found.is_empty() {
        return json!({ "commands": [], "groups": groups(), "note": "Nothing matched. These are the groups of commands per app; search for one of them, or use other words." });
    }
    let total = found.len();
    let (mut full, mut more, mut used) = (Vec::new(), Vec::new(), 0);
    for (app, command) in found.into_iter().take(max.max(1)).map(|i| all[i]) {
        let mut one = json!({ "app": app, "command": command.id, "description": command.description, "params": command.params });
        if command.needs_app {
            one["needsApp"] = true.into();
        }
        let size = one.to_string().len();
        if full.is_empty() || used + size <= ROOM {
            used += size;
            full.push(one);
        } else {
            more.push(json!({ "app": app, "command": command.id, "about": short(&command.description) }));
        }
    }
    let mut answer = json!({ "commands": full, "total": total });
    if !more.is_empty() {
        answer["more"] = json!(more);
        answer["note"] = "Search for the exact name of a command under more to get its parameters.".into();
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str, description: &str) -> Command {
        Command { id: id.into(), description: description.into(), params: json!({ "type": "object" }), needs_app: false, keywords: Vec::new() }
    }

    fn commands(list: Vec<Command>) -> Commands {
        Commands { list, ..Commands::default() }
    }

    #[test]
    fn searches_all_apps_at_once() {
        let planner = commands(vec![command("task.add", "Create tasks."), command("task.delete", "Delete tasks.")]);
        let cad = commands(vec![command("draw_line", "Draws a line."), command("layer_add", "Adds a layer.")]);
        let apps = [("planner", &planner), ("cad", &cad)];
        let found = find(&apps, "add task", 10);
        assert_eq!((found["commands"][0]["app"].as_str(), found["commands"][0]["command"].as_str()), (Some("planner"), Some("task.add")));
        assert!(found["commands"][0]["params"].is_object());
        assert_eq!(find(&apps, "lines", 10)["commands"][0]["command"], "draw_line");
        // De precieze naam wint, ook als andere woorden beter scoren.
        assert_eq!(find(&apps, "task.delete", 1)["commands"][0]["command"], "task.delete");
        // Niets gevonden of niets gevraagd: dan ziet de AI waar hij verder kan zoeken.
        assert_eq!(find(&apps, "zebra", 10)["groups"], json!({ "planner": ["task"], "cad": ["draw", "layer"] }));
        assert_eq!(find(&apps, "", 10)["groups"]["planner"], json!(["task"]));
        assert_eq!(find(&apps[..1], "", 10)["names"], json!(["task.add", "task.delete"]));
    }

    #[test]
    fn a_long_answer_stays_short() {
        let long = commands((0..30).map(|n| command(&format!("task.a{n}"), &format!("About tasks. {}", "x".repeat(2000)))).collect());
        let found = find(&[("planner", &long)], "task", 20);
        assert_eq!(found["total"], 30);
        assert_eq!(found["commands"].as_array().unwrap().len() + found["more"].as_array().unwrap().len(), 20);
        assert_eq!(found["more"][0]["about"], "About tasks");
        assert!(found.to_string().len() < ROOM + 4000);
    }

    #[test]
    fn asks_an_app_until_every_command_is_known() {
        // Zoals Planner: hoogstens twee per antwoord, en `c.c` geeft hij nooit. Zoals Calc: bij
        // een ruime vraag de laatste zonder parameters.
        let all = ["a.a", "a.b", "b.a", "b.b", "c.c"];
        let mut asked = 0;
        let list = ask_all(|arguments| {
            asked += 1;
            Ok(match arguments["search"].as_str() {
                None => json!({ "names": all }),
                Some(words) => json!({ "commands": all.iter().filter(|c| c.contains(words) && **c != "c.c").take(2).map(|c| if words == "." && *c == "a.b" { json!({ "id": c, "description": "x" }) } else { json!({ "id": c, "description": "x", "params": {}, "needsApp": true, "changes": true }) }).collect::<Vec<_>>() }),
            })
        })
        .unwrap();
        assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), all);
        assert!(list[3].needs_app && list[4].description.is_empty());
        assert!(list[1].params.is_object());
        assert_eq!(asked, 6);
        assert!(ask_all(|_| Ok(json!({}))).is_err());
    }

    #[test]
    fn reads_the_list_of_a_cli_and_keeps_it_per_version() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app");
        std::fs::write(&exe, "1").unwrap();
        let app = App { id: "x".into(), name: "X".into(), exe: exe.clone(), key: Some("x".into()), cli: None };
        let text = br#"{"app":"planner","name":"P","version":"1","commands":[{"id":"a.b","description":"d","params":{},"needsApp":false,"changes":true,"keywords":["k"]}]}"#;
        let commands = Commands::from_cli(&app, text).unwrap();
        assert_eq!((commands.runner.as_deref(), commands.list[0].keywords.as_slice()), (Some("planner_command_run"), ["k".to_string()].as_slice()));
        assert_eq!(Commands::from_cli(&app, br#"[{"id":"a.b"}]"#).unwrap().runner.as_deref(), Some("x_command_run"));
        assert!(Commands::from_cli(&app, b"Usage: app").is_none());

        let kept = dir.path().join("x.json");
        commands.save(&kept).unwrap();
        assert_eq!(Commands::load(&kept, &app), Some(commands));
        std::fs::write(&exe, "newer").unwrap();
        assert_eq!(Commands::load(&kept, &app), None);
    }
}
