//! De MCP-server "OpenAEC": één verbinding, alle geïnstalleerde tools.
//!
//! Alles wat een app kan, is een opdracht. Alle apps samen hebben er honderden, en
//! die allemaal vooraf aan een AI geven kost te veel ruimte in elk gesprek. De
//! server geeft daarom steeds dezelfde drie tools: welke apps er zijn, zoeken in
//! de opdrachten van alle apps tegelijk, en opdrachten uitvoeren. Zelf voegt hij
//! geen opdrachten toe: hij zoekt ze en geeft ze door.

use super::apps::{listed, quiet, reach, refuses, Connection, Reach, START};
use super::commands::{self, Commands};
use super::{App, Settings};
use openaec_command::link::WhenClosed;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Zoveel treffers geeft een zoekvraag als de AI niets zegt.
const FOUND: usize = 10;
/// Zoveel opdrachten mogen er in één keer, net als bij de apps zelf.
const BATCH: usize = 500;

const INSTRUCTIONS: &str = "OpenAEC gives you the building software installed on this computer: CAD, PDF, planning, calculation and more. \
Everything an app can do is a command. Find commands in all apps at once with openaec_command_search, in English, then run them with openaec_command_run. \
openaec_apps lists the apps you may use.";

/// Zo lang wacht zoeken in alle apps op een app waarvan de opdrachten nog niet bekend zijn.
const SEARCH: Duration = Duration::from_secs(10);
/// Zo lang slaat het daarna een app over die daar te lang over deed.
const SKIP: Duration = Duration::from_secs(120);
const SKIP_FROM: Duration = Duration::from_secs(5);
/// Zo vaak kijkt de server of hij een app los moet laten.
pub const WATCH: Duration = Duration::from_secs(1);

type Link = Arc<Mutex<Option<Connection>>>;
type Known = Arc<Mutex<Option<Arc<Commands>>>>;

struct Gateway {
    settings: Box<dyn Fn() -> Settings + Send + Sync>,
    links: Mutex<HashMap<String, Link>>,
    /// De opdrachten van elke app, per versie bewaard in deze map.
    known: Mutex<HashMap<String, Known>>,
    folder: Option<PathBuf>,
    /// Hoe het AI-programma zichzelf noemt.
    client: Mutex<String>,
    /// Vraag de gebruiker of dit AI-programma erbij mag.
    ask: Box<dyn Fn(&str) + Send + Sync>,
    asked: AtomicBool,
    /// Apps die niet op tijd antwoordden bij het zoeken in alle apps: sinds wanneer, en waarom.
    silent: Mutex<HashMap<String, (Instant, String)>>,
}

/// Draait tot het AI-programma de verbinding sluit.
pub fn serve() {
    let gateway = Gateway::new(Settings::now, crate::folders::state().map(|d| d.join("commands")));
    let gateway = Arc::new(Gateway { ask: Box::new(|name| drop(super::agent::ask(None, name))), ..gateway });
    let output = Arc::new(Mutex::new(std::io::stdout()));
    let watcher = gateway.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(WATCH);
        watcher.let_go();
    });
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        // Elke vraag apart, zodat een lange opdracht in de ene app de rest niet ophoudt.
        let (gateway, output) = (gateway.clone(), output.clone());
        std::thread::spawn(move || {
            let answer = match serde_json::from_str::<Value>(&line) {
                Ok(message) => gateway.handle(&message),
                Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
            };
            if let Some(answer) = answer {
                let mut output = output.lock().unwrap_or_else(|e| e.into_inner());
                let _ = writeln!(output, "{answer}").and_then(|_| output.flush());
            }
        });
    }
    gateway.close();
}

/// Eén vraag, voor een agent die nog geen verbinding heeft: `launcher-cli call`.
pub fn call(tool: &str, arguments: &Value) -> Result<String, String> {
    let gateway = Gateway::new(Settings::now, crate::folders::state().map(|d| d.join("commands")));
    let gateway = Gateway { ask: Box::new(|name| drop(super::agent::ask(None, name))), ..gateway };
    let answer = gateway.call(tool, arguments);
    gateway.close();
    let answer = answer?;
    let text = answer["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n");
    if answer["isError"] == true { Err(text) } else { Ok(text) }
}

impl Gateway {
    fn new(settings: impl Fn() -> Settings + Send + Sync + 'static, folder: Option<PathBuf>) -> Self {
        Self { settings: Box::new(settings), links: Mutex::default(), known: Mutex::default(), folder, client: Mutex::default(), ask: Box::new(|_| {}), asked: AtomicBool::new(false), silent: Mutex::default() }
    }

    /// Sluit wat voor een AI gestart is.
    fn close(&self) {
        let links = std::mem::take(&mut *self.links.lock().unwrap_or_else(|e| e.into_inner()));
        // Tegelijk, zodat het AI-programma niet per app hoeft te wachten.
        let closing: Vec<_> = links.into_values().map(|link| std::thread::spawn(move || drop(link))).collect();
        for thread in closing {
            let _ = thread.join();
        }
    }

    /// Sluit de verbinding met apps waar een AI niet (meer) bij mag, of die net
    /// bijgewerkt worden. Een opdracht die nog loopt, mag eerst klaar zijn.
    fn let_go(&self) {
        let mut links = self.links.lock().unwrap_or_else(|e| e.into_inner());
        if links.is_empty() {
            return;
        }
        let settings = (self.settings)();
        let keep = |id: &String| settings.allowed().any(|a| a.id == *id) && !settings.paused.contains(id);
        let gone: Vec<String> = links.keys().filter(|id| !keep(id)).cloned().collect();
        let closing: Vec<Link> = gone.iter().filter_map(|id| links.remove(id)).collect();
        // Sluiten kan even duren; ondertussen kan een andere app gewoon door.
        drop(links);
        drop(closing);
    }

    /// Antwoord op één bericht; `None` bij een melding.
    fn handle(&self, message: &Value) -> Option<Value> {
        let id = message.get("id")?;
        let params = &message["params"];
        let result = match message["method"].as_str().unwrap_or("") {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or("");
                let name = ["title", "name"].iter().find_map(|key| params["clientInfo"][key].as_str());
                *self.client.lock().unwrap_or_else(|e| e.into_inner()) = name.unwrap_or("").into();
                json!({
                    "protocolVersion": if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[0] },
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "openaec", "title": "OpenAEC", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools() }),
            // Een fout gaat als uitkomst terug, zodat de AI leest wat er mis is.
            "tools/call" => self
                .call(params["name"].as_str().unwrap_or(""), params.get("arguments").unwrap_or(&json!({})))
                .unwrap_or_else(|error| json!({ "content": [{ "type": "text", "text": error }], "isError": true })),
            other => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Method not found: {other}") } })),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn call(&self, tool: &str, arguments: &Value) -> Result<Value, String> {
        let settings = (self.settings)();
        if !settings.enabled {
            // Eén keer per verbinding: een agent die blijft proberen, mag niet blijven vragen.
            if !self.asked.swap(true, Ordering::Relaxed) {
                (self.ask)(&self.client.lock().unwrap_or_else(|e| e.into_inner()));
            }
            return Err("AI is turned off in the OpenAEC Installer. It now asks the user whether you may use their apps; try again when they have allowed it. They can also turn it on themselves on the AI page.".into());
        }
        let text = |name: &str| arguments[name].as_str().filter(|t| !t.is_empty());
        let app = |id: &str| allowed(&settings, id);
        match tool {
            "openaec_apps" => {
                let apps: Vec<Value> = settings
                    .allowed()
                    .map(|a| {
                        let why = refuses(a);
                        let mut app = json!({ "app": a.id, "name": a.name, "available": why.is_none() });
                        if let Some(why) = why {
                            app["why"] = why.into();
                        }
                        app
                    })
                    .collect();
                Ok(answer(json!({ "apps": apps, "note": "why says what keeps you out of an app now. A closed app starts by itself when you run a command." })))
            }
            "openaec_command_search" => {
                let words = text("search").unwrap_or("");
                let max = arguments["max"].as_u64().map_or(FOUND, |n| n as usize);
                Ok(answer(match text("app") {
                    Some(id) => {
                        let app = app(id)?;
                        commands::find(&[(&app.id, &*self.commands(app, true)?)], words, max)
                    }
                    None => self.search_all(&settings, words, max),
                }))
            }
            "openaec_command_run" => {
                let app = app(text("app").ok_or("Give the id of an app; openaec_command_search gives it with every command.")?)?;
                self.run(app, &arguments["commands"])
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    /// Zoek in alle apps waar een AI bij mag. Een app waarvan de opdrachten nog niet
    /// bekend zijn en die daarvoor open moet, komt in `notSearched`: zoeken opent
    /// geen vensters.
    fn search_all(&self, settings: &Settings, words: &str, max: usize) -> Value {
        let apps: Vec<&App> = settings.allowed().filter(|a| reach(a).is_some() && !settings.paused.contains(&a.id)).collect();
        // Tegelijk, en een app die net niet antwoordde slaat hij even over: één vastgelopen
        // app houdt het zoeken in de andere niet op.
        let read: Vec<Result<Arc<Commands>, String>> = std::thread::scope(|scope| {
            let reading: Vec<_> = apps.iter().map(|app| scope.spawn(|| self.commands_quietly(app))).collect();
            reading.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("Its commands could not be read.".into()))).collect()
        });
        let known: Vec<(&str, &Commands)> = apps.iter().zip(&read).filter_map(|(app, r)| Some((app.id.as_str(), &**r.as_ref().ok()?))).collect();
        let missing: Vec<Value> = apps.iter().zip(&read).filter_map(|(app, r)| Some(json!({ "app": app.id, "why": r.as_ref().err()? }))).collect();
        let mut found = commands::find(&known, words, max);
        if !missing.is_empty() {
            found["notSearched"] = json!(missing);
        }
        found
    }

    fn commands_quietly(&self, app: &App) -> Result<Arc<Commands>, String> {
        let silent = || self.silent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, why)) = silent().get(&app.id).filter(|(since, _)| since.elapsed() < SKIP) {
            return Err(why.clone());
        }
        let since = Instant::now();
        let read = self.commands(app, false);
        // Een app die meteen nee zegt, kost niets om nog eens te vragen.
        if let Some(why) = read.as_ref().err().filter(|_| since.elapsed() > SKIP_FROM) {
            silent().insert(app.id.clone(), (Instant::now(), why.clone()));
        }
        read
    }

    /// De opdrachten van een app. `open`: hij mag er een venster voor openen.
    fn commands(&self, app: &App, open: bool) -> Result<Arc<Commands>, String> {
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner()).entry(app.id.clone()).or_default().clone();
        let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(commands) = known.as_ref().filter(|c| c.fits(app)) {
            return Ok(commands.clone());
        }
        let file = self.folder.as_ref().map(|f| f.join(format!("{}.json", app.id)));
        let kept = file.as_ref().and_then(|f| Commands::load(f, app));
        let commands = match kept {
            Some(kept) => kept,
            None => {
                let read = self.read(app, open)?;
                if let Some(file) = &file {
                    // Lukt bewaren niet, dan leest de volgende keer hem opnieuw.
                    let _ = read.save(file);
                }
                read
            }
        };
        Ok(known.insert(Arc::new(commands)).clone())
    }

    fn read(&self, app: &App, open: bool) -> Result<Commands, String> {
        if let Some(commands) = listed(app) {
            return Ok(commands);
        }
        if !open && !quiet(app) {
            return Err(refuses(app).unwrap_or_else(|| format!("{} is closed and its commands are not known yet. Give app: \"{}\" to open it and search it.", app.name, app.id)));
        }
        // Deze app sluit als zijn verbinding sluit, dus die blijft open.
        if matches!(reach(app), Some(Reach::Window(_))) {
            return self.with(app, |c| Commands::read(app, c));
        }
        // Een eigen verbinding: een opdracht die in deze app loopt, houdt zoeken niet op.
        let mut connection = Connection::open(app, self.when_closed(), if open { START } else { SEARCH })?;
        let commands = Commands::read(app, &mut connection);
        std::thread::spawn(move || drop(connection));
        commands
    }

    /// Voer opdrachten na elkaar uit, tot de eerste fout.
    fn run(&self, app: &App, calls: &Value) -> Result<Value, String> {
        let calls = calls.as_array().filter(|c| !c.is_empty() && c.len() <= BATCH).ok_or_else(|| format!("commands is a list of 1 to {BATCH} of {{command, params}}."))?;
        let id = |call: &Value| call["command"].as_str().unwrap_or("").to_string();
        let known = self.commands(app, true)?;
        // Een app met een eigen tool voor opdrachten kijkt ze zelf na en meldt fouten beter.
        if let Some(runner) = &known.runner {
            return self.with(app, |c| c.call(runner, &json!({ "commands": calls })).map(checked));
        }
        if let Some(wrong) = calls.iter().map(id).find(|id| known.find(id).is_none()) {
            return Err(format!("Nothing was run. {} has no command {wrong}. Look for it with openaec_command_search.", app.name));
        }
        let empty = json!({});
        self.with(app, |c| {
            let mut content = Vec::new();
            for (i, call) in calls.iter().enumerate() {
                let mut result = c.call(&id(call), call.get("params").unwrap_or(&empty)).map(checked).map_err(|e| if i == 0 { e } else { format!("Command {} of {} failed: {e} The ones before it were carried out.", i + 1, calls.len()) })?;
                let failed = result["isError"] == true;
                if calls.len() == 1 {
                    return Ok(result);
                }
                if let Value::Array(part) = result["content"].take() {
                    content.extend(part);
                }
                if failed {
                    content.push(json!({ "type": "text", "text": format!("Command {} of {} failed. The ones before it were carried out, the ones after it were not.", i + 1, calls.len()) }));
                    return Ok(json!({ "content": content, "isError": true }));
                }
            }
            Ok(json!({ "content": content }))
        })
    }

    fn when_closed(&self) -> WhenClosed {
        (self.settings)().work.unwrap_or_default().when_app_closed
    }

    /// Gebruik de open verbinding met een app, of maak er een. Is de app intussen
    /// gesloten, dan is de verbinding weg en maakt de volgende vraag een nieuwe:
    /// een opdracht herhalen we nooit zelf, want hij kan al uitgevoerd zijn.
    fn with<T>(&self, app: &App, act: impl FnOnce(&mut Connection) -> Result<T, String>) -> Result<T, String> {
        let link = self.links.lock().unwrap_or_else(|e| e.into_inner()).entry(app.id.clone()).or_default().clone();
        let mut link = link.lock().unwrap_or_else(|e| e.into_inner());
        // Een vraag kan hier lang gewacht hebben, en de gebruiker kan intussen nee zeggen.
        let settings = (self.settings)();
        if !settings.enabled {
            return Err("The user turned AI off in the OpenAEC Installer. Nothing was run.".into());
        }
        allowed(&settings, &app.id)?;
        if link.as_mut().is_some_and(|c| !c.alive()) {
            *link = None;
        }
        let connection = match link.as_mut() {
            Some(connection) => connection,
            None => link.insert(Connection::open(app, self.when_closed(), START)?),
        };
        act(connection)
    }
}

/// De app met deze id, als een AI er nu bij mag.
fn allowed<'a>(settings: &'a Settings, id: &str) -> Result<&'a App, String> {
    if let Some(app) = settings.allowed().find(|a| a.id == id) {
        if settings.paused.contains(&app.id) {
            return Err(format!("{} is being updated or removed. Try again in a minute.", app.name));
        }
        return Ok(app);
    }
    Err(match settings.apps.iter().find(|a| a.id == id) {
        Some(app) => format!("The user does not let an AI use {}. They can change that on the AI page of the OpenAEC Installer.", app.name),
        None => format!("{id} is not installed. openaec_apps lists the apps you can use."),
    })
}

/// Sommige apps melden een fout alleen in hun antwoord, als `{"ok": false, "error": …}`. Zonder
/// `isError` leest een AI dat als gelukt, en zou de volgende opdracht gewoon doorgaan.
fn checked(mut result: Value) -> Value {
    let failed = |value: &Value| value["ok"] == false && value.get("error").is_some_and(|error| !error.is_null());
    let in_text = |part: &Value| part["text"].as_str().and_then(|text| serde_json::from_str(text).ok()).is_some_and(|value| failed(&value));
    if failed(&result["structuredContent"]) || result["content"].as_array().is_some_and(|parts| parts.iter().any(in_text)) {
        result["isError"] = true.into();
    }
    result
}

fn answer(value: Value) -> Value {
    json!({ "content": [{ "type": "text", "text": value.to_string() }] })
}

fn tools() -> Value {
    json!([
        {
            "name": "openaec_apps",
            "description": "The OpenAEC building software on this computer that you may use.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "openaec_command_search",
            "description": "Find commands in all apps at once by a few English words, best match first, with their parameters. Everything an app can do is a command.",
            "inputSchema": { "type": "object", "properties": {
                "search": { "type": "string", "description": "What you want to do, such as add task, or the exact name of a command. Leave out to see the groups of commands per app." },
                "app": { "type": "string", "description": "Only this app. Opens it when its commands are not known yet." },
                "max": { "type": "integer", "minimum": 1, "default": FOUND, "description": "The most commands to get back; total says how many matched." }
            }, "additionalProperties": false },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "openaec_command_run",
            "description": "Run one or more commands of one app, one after the other. It stops at the first one that fails; what was done before that stays done. A closed app starts by itself.",
            "inputSchema": { "type": "object", "properties": {
                "app": { "type": "string", "description": "The app, as openaec_command_search gives it." },
                "commands": { "type": "array", "minItems": 1, "maxItems": BATCH, "items": { "type": "object", "properties": {
                    "command": { "type": "string", "description": "The name of the command, exactly as openaec_command_search gives it." },
                    "params": { "type": "object", "description": "The parameters of the command." }
                }, "required": ["command"], "additionalProperties": false } }
            }, "required": ["app", "commands"], "additionalProperties": false },
            "annotations": { "readOnlyHint": false, "destructiveHint": true }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gateway(enabled: bool, blocked: &[&str], apps: Vec<App>) -> Gateway {
        let settings = Settings { enabled, blocked: blocked.iter().map(|s| s.to_string()).collect(), apps, ..Settings::default() };
        Gateway::new(move || settings.clone(), None)
    }

    fn ask(gateway: &Gateway, tool: &str, arguments: Value) -> (bool, String) {
        let answer = gateway.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })).unwrap();
        (answer["result"]["isError"] == true, answer["result"]["content"][0]["text"].as_str().unwrap().to_string())
    }

    fn app(id: &str, exe: &str) -> App {
        App { id: id.into(), name: id.into(), exe: exe.into(), key: None, cli: None }
    }

    #[test]
    fn speaks_the_protocol() {
        let gateway = gateway(true, &[], vec![]);
        let ask = |method: &str| gateway.handle(&json!({ "id": 1, "method": method, "params": { "protocolVersion": "2025-03-26" } })).unwrap();
        assert_eq!(ask("initialize")["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(ask("tools/list")["result"]["tools"].as_array().unwrap().len(), 3);
        assert_eq!(ask("nope")["error"]["code"], -32601);
        assert_eq!(gateway.handle(&json!({ "method": "notifications/initialized" })), None);
    }

    #[test]
    fn keeps_closed_what_the_user_closed() {
        let apps = || vec![app("open-cad-studio", "/none"), app("open-paint-studio", "/none")];
        let (failed, text) = ask(&gateway(false, &[], apps()), "openaec_apps", json!({}));
        assert!(failed && text.contains("asks the user"));

        let partly = gateway(true, &["open-cad-studio"], apps());
        let (_, text) = ask(&partly, "openaec_apps", json!({}));
        assert!(!text.contains("open-cad-studio") && text.contains(r#""available":false"#));
        for tool in ["openaec_command_search", "openaec_command_run"] {
            let (failed, text) = ask(&partly, tool, json!({ "app": "open-cad-studio", "commands": [{ "command": "x" }] }));
            assert!(failed && text.contains("does not let an AI"), "{text}");
        }
        assert!(ask(&partly, "openaec_command_search", json!({ "app": "open-pdf-studio" })).1.contains("not installed"));
        assert!(ask(&partly, "openaec_command_search", json!({ "app": "open-paint-studio" })).1.contains("no AI connection yet"));

        // Een opdracht die op zijn beurt wachtte terwijl de gebruiker nee zei, gaat niet meer door.
        for later in [gateway(false, &[], apps()), partly] {
            assert!(later.with(&apps()[0], |_| Ok(())).is_err_and(|why| why.contains("The user")));
        }
    }

    #[test]
    fn an_app_that_hangs_does_not_hold_up_the_search() {
        let gateway = gateway(true, &[], vec![app("open-cad-studio", "/none")]);
        let since = Instant::now().checked_sub(SKIP / 2).unwrap_or_else(Instant::now);
        gateway.silent.lock().unwrap().insert("open-cad-studio".into(), (since, "It hangs.".into()));
        assert!(ask(&gateway, "openaec_command_search", json!({ "search": "x" })).1.contains(r#""why":"It hangs.""#));
        // Wie naar deze app zelf vraagt, krijgt haar wel.
        assert!(ask(&gateway, "openaec_command_search", json!({ "search": "x", "app": "open-cad-studio" })).1.contains("did not start"));
    }

    /// Een nagebootste app die over stdin en stdout praat, met wat losse tekst ertussen.
    #[cfg(unix)]
    #[test]
    fn passes_a_call_on_to_an_app() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app");
        std::fs::write(
            &exe,
            r#"#!/bin/sh
[ "$1" = "--mcp" ] || exit 1
echo starting
while read -r line; do
  id=$(printf %s "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *notifications/*) ;;
    *tools/list*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"tools":[{"name":"line","description":"Draws a line","inputSchema":{}},{"name":"quit","description":"Closes the app","inputSchema":{}},{"name":"wrong","description":"Fails","inputSchema":{}}]}}' ;;
    *'"quit"'*) exit 0 ;;
    *'"name":"wrong"'*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"content":[{"type":"text","text":"{\"error\":\"not found\",\"ok\":false}"}]}}' ;;
    *tools/call*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"content":[{"type":"text","text":"done"}]}}' ;;
    *) echo '{"jsonrpc":"2.0","id":'$id',"result":{}}' ;;
  esac
done
"#,
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let gateway = gateway(true, &[], vec![app("open-cad-studio", exe.to_str().unwrap()), app("open-planner-studio", "/none")]);
        let (_, found) = ask(&gateway, "openaec_command_search", json!({ "search": "drawing lines" }));
        assert!(found.contains(r#""command":"line""#), "{found}");
        // Planner is dicht: zoeken opent hem niet, maar zegt het wel.
        assert!(found.contains(r#""notSearched":[{"app":"open-planner-studio""#), "{found}");
        // Zoeken laat geen verbinding openstaan.
        assert!(gateway.links.lock().unwrap().is_empty());
        let run = |commands: Value| ask(&gateway, "openaec_command_run", json!({ "app": "open-cad-studio", "commands": commands }));
        let line = json!({ "command": "line", "params": { "to": [1, 2] } });
        assert_eq!(run(json!([line])), (false, "done".into()));
        assert!(run(json!([line, { "command": "circle" }])).1.starts_with("Nothing was run."));
        assert!(run(json!([])).0);
        // Een app die een fout alleen in haar antwoord zet: ook dan stopt het daar.
        let wrong = json!({ "command": "wrong" });
        assert!(run(json!([wrong])).0);
        let stopped = gateway.run(&app("open-cad-studio", exe.to_str().unwrap()), &json!([line, wrong, line])).unwrap();
        assert!(stopped["isError"] == true && stopped["content"].as_array().unwrap().len() == 3 && stopped["content"][2]["text"].as_str().unwrap().starts_with("Command 2 of 3 failed"), "{stopped}");
        // De app sluit: dat is één fout, en de volgende opdracht start hem opnieuw.
        assert!(run(json!([line, { "command": "quit" }])).1.contains("Command 2 of 2 failed"));
        assert_eq!(run(json!([line])), (false, "done".into()));

        // Bijwerken: de server sluit de app en houdt nieuwe opdrachten tegen.
        gateway.let_go();
        assert_eq!(gateway.links.lock().unwrap().len(), 1);
        let mut paused = (gateway.settings)();
        paused.paused.push("open-cad-studio".into());
        let gateway = Gateway { settings: Box::new(move || paused.clone()), ..gateway };
        gateway.let_go();
        assert!(gateway.links.lock().unwrap().is_empty());
        assert!(ask(&gateway, "openaec_command_run", json!({ "app": "open-cad-studio", "commands": [line] })).1.contains("being updated"));
    }
}
