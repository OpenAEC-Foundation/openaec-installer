//! De MCP-server "OpenAEC": één verbinding, alle geïnstalleerde tools.
//!
//! Alle tools samen hebben honderden opdrachten. Die allemaal vooraf aan een AI
//! geven kost te veel ruimte in elk gesprek. De server geeft daarom steeds
//! dezelfde drie: welke apps er zijn, wat een app kan, en een opdracht uitvoeren.
//! Zo hoeft er ook niets te veranderen als een app erbij komt of weggaat.

use super::apps::{reach, Connection};
use super::{App, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Tot zoveel opdrachten gaat de volledige beschrijving mee; daarboven alleen naam en eerste zin.
const FULL: usize = 12;

const INSTRUCTIONS: &str = "OpenAEC gives you the building software installed on this computer: CAD, PDF, planning, calculation and more. \
Start with openaec_apps to see which apps you may use. Find what an app can do with openaec_tools, then run it with openaec_call.";

/// Zo vaak kijkt de server of hij een app los moet laten.
pub const WATCH: Duration = Duration::from_secs(1);

type Link = Arc<Mutex<Option<Connection>>>;

struct Gateway {
    settings: Box<dyn Fn() -> Settings + Send + Sync>,
    links: Mutex<HashMap<String, Link>>,
}

/// Draait tot het AI-programma de verbinding sluit.
pub fn serve() {
    #[cfg(windows)]
    keep_pipes_private();
    let gateway = Arc::new(Gateway::new(|| Settings::load().unwrap_or_default()));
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

/// Op Windows erft elk programma dat de server start ook de pijpen naar het
/// AI-programma. Een app die openblijft, houdt die dan vast.
#[cfg(windows)]
fn keep_pipes_private() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: alleen een vlag op de eigen handles; een ongeldige handle geeft een fout terug.
        unsafe {
            SetHandleInformation(GetStdHandle(id), HANDLE_FLAG_INHERIT, 0);
        }
    }
}

impl Gateway {
    fn new(settings: impl Fn() -> Settings + Send + Sync + 'static) -> Self {
        Self { settings: Box::new(settings), links: Mutex::default() }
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
            return Err("The user has turned off AI in the OpenAEC Installer. Ask them to turn it on under Connect AI.".into());
        }
        let text = |name: &str| arguments[name].as_str().filter(|t| !t.is_empty());
        let app = || -> Result<&App, String> {
            let id = text("app").ok_or("Give the id of an app. openaec_apps lists them.")?;
            if let Some(app) = settings.allowed().find(|a| a.id == id) {
                if settings.paused.contains(&app.id) {
                    return Err(format!("{} is being updated or removed. Try again in a minute.", app.name));
                }
                return Ok(app);
            }
            let known = settings.apps.iter().find(|a| a.id == id);
            Err(match known {
                Some(app) => format!("The user does not let an AI use {}. They can change that in the OpenAEC Installer under Connect AI.", app.name),
                None => format!("{id} is not installed. openaec_apps lists the apps you can use."),
            })
        };
        match tool {
            "openaec_apps" => {
                let apps: Vec<Value> = settings
                    .allowed()
                    .map(|a| json!({ "app": a.id, "name": a.name, "available": reach(&a.id).is_some() }))
                    .collect();
                Ok(answer(json!({ "apps": apps, "note": "An app with available: false is installed but has no AI connection yet. A closed app starts by itself." })))
            }
            "openaec_tools" => {
                let app = app()?;
                let list = self.with(app, |c| c.tools())?;
                Ok(answer(describe(list, text("search").unwrap_or(""))))
            }
            "openaec_call" => {
                let app = app()?;
                let name = text("tool").ok_or("Give the name of a tool. openaec_tools lists them.")?;
                let empty = json!({});
                self.with(app, |c| c.call(name, arguments.get("arguments").unwrap_or(&empty)))
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    /// Gebruik de open verbinding met een app, of maak er een. Is de app intussen
    /// gesloten, dan is de verbinding weg en maakt de volgende vraag een nieuwe:
    /// een opdracht herhalen we nooit zelf, want hij kan al uitgevoerd zijn.
    fn with<T>(&self, app: &App, act: impl FnOnce(&mut Connection) -> Result<T, String>) -> Result<T, String> {
        let link = self.links.lock().unwrap_or_else(|e| e.into_inner()).entry(app.id.clone()).or_default().clone();
        let mut link = link.lock().unwrap_or_else(|e| e.into_inner());
        if link.as_mut().is_some_and(|c| !c.alive()) {
            *link = None;
        }
        let connection = match link.as_mut() {
            Some(connection) => connection,
            None => link.insert(Connection::open(app)?),
        };
        act(connection)
    }
}

fn answer(value: Value) -> Value {
    json!({ "content": [{ "type": "text", "text": value.to_string() }] })
}

/// De opdrachten van een app. Zoeken kijkt of elk woord in de naam of de uitleg staat.
fn describe(tools: Vec<Value>, search: &str) -> Value {
    let words: Vec<String> = search.to_lowercase().split_whitespace().map(String::from).collect();
    let found: Vec<Value> = tools
        .into_iter()
        .filter(|t| {
            let text = format!("{} {}", t["name"].as_str().unwrap_or(""), t["description"].as_str().unwrap_or("")).to_lowercase();
            words.iter().all(|w| text.contains(w))
        })
        .collect();
    if found.len() <= FULL {
        return json!({ "tools": found });
    }
    let short: Vec<Value> = found
        .iter()
        .map(|t| {
            let text = t["description"].as_str().unwrap_or("");
            json!({ "name": t["name"], "description": text.split(['\n']).next().unwrap_or("").split(". ").next().unwrap_or("") })
        })
        .collect();
    json!({ "tools": short, "note": format!("{} tools, in short. Search with a few words, or for the name of one tool, to get their parameters.", short.len()) })
}

fn tools() -> Value {
    let app = json!({ "type": "string", "description": "The id of the app, from openaec_apps." });
    json!([
        {
            "name": "openaec_apps",
            "description": "The OpenAEC building software on this computer that you may use.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "openaec_tools",
            "description": "What an app can do: its tools and their parameters. Use search to narrow a long list. Starts the app when it is closed.",
            "inputSchema": { "type": "object", "properties": { "app": app, "search": { "type": "string", "description": "Only tools with these words in their name or description." } }, "required": ["app"], "additionalProperties": false },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "openaec_call",
            "description": "Run one tool of an app. Look up its parameters with openaec_tools first.",
            "inputSchema": { "type": "object", "properties": { "app": app, "tool": { "type": "string", "description": "The name of the tool, exactly as openaec_tools gives it." }, "arguments": { "type": "object", "description": "The parameters of the tool." } }, "required": ["app", "tool"], "additionalProperties": false }
        }
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gateway(enabled: bool, blocked: &[&str], apps: Vec<App>) -> Gateway {
        let settings = Settings { enabled, blocked: blocked.iter().map(|s| s.to_string()).collect(), apps, ..Settings::default() };
        Gateway::new(move || settings.clone())
    }

    fn ask(gateway: &Gateway, tool: &str, arguments: Value) -> (bool, String) {
        let answer = gateway.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })).unwrap();
        (answer["result"]["isError"] == true, answer["result"]["content"][0]["text"].as_str().unwrap().to_string())
    }

    fn app(id: &str, exe: &str) -> App {
        App { id: id.into(), name: id.into(), exe: exe.into() }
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
        let apps = || vec![app("open-cad-studio", "/none"), app("open-calc-studio", "/none")];
        let (failed, text) = ask(&gateway(false, &[], apps()), "openaec_apps", json!({}));
        assert!(failed && text.contains("turned off AI"));

        let partly = gateway(true, &["open-cad-studio"], apps());
        let (_, text) = ask(&partly, "openaec_apps", json!({}));
        assert!(!text.contains("open-cad-studio") && text.contains(r#""available":false"#));
        for tool in ["openaec_tools", "openaec_call"] {
            let (failed, text) = ask(&partly, tool, json!({ "app": "open-cad-studio", "tool": "x" }));
            assert!(failed && text.contains("does not let an AI"), "{text}");
        }
        assert!(ask(&partly, "openaec_tools", json!({ "app": "open-pdf-studio" })).1.contains("not installed"));
        assert!(ask(&partly, "openaec_tools", json!({ "app": "open-calc-studio" })).1.contains("no AI connection yet"));
    }

    #[test]
    fn a_long_list_is_short_until_you_search() {
        let tools: Vec<Value> = (0..40).map(|n| json!({ "name": format!("draw_{n}"), "description": "Draws a line. And more.", "inputSchema": {} })).collect();
        let all = describe(tools.clone(), "");
        assert_eq!(all["tools"][0], json!({ "name": "draw_0", "description": "Draws a line" }));
        let one = describe(tools.clone(), "LINE draw_39");
        assert_eq!(one["tools"], json!([tools[39]]));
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
    *tools/list*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"tools":[{"name":"line","description":"Draws","inputSchema":{}}]}}' ;;
    *'"quit"'*) exit 0 ;;
    *tools/call*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"content":[{"type":"text","text":"done"}]}}' ;;
    *) echo '{"jsonrpc":"2.0","id":'$id',"result":{}}' ;;
  esac
done
"#,
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let gateway = gateway(true, &[], vec![app("open-cad-studio", exe.to_str().unwrap())]);
        assert!(ask(&gateway, "openaec_tools", json!({ "app": "open-cad-studio" })).1.contains("Draws"));
        let line = json!({ "app": "open-cad-studio", "tool": "line", "arguments": { "to": [1, 2] } });
        assert_eq!(ask(&gateway, "openaec_call", line.clone()), (false, "done".into()));
        // De app sluit: dat is één fout, en de volgende opdracht start hem opnieuw.
        assert!(ask(&gateway, "openaec_call", json!({ "app": "open-cad-studio", "tool": "quit" })).0);
        assert_eq!(ask(&gateway, "openaec_call", line.clone()), (false, "done".into()));

        // Bijwerken: de server sluit de app en houdt nieuwe opdrachten tegen.
        gateway.let_go();
        assert_eq!(gateway.links.lock().unwrap().len(), 1);
        let mut paused = (gateway.settings)();
        paused.paused.push("open-cad-studio".into());
        let gateway = Gateway { settings: Box::new(move || paused.clone()), links: gateway.links };
        gateway.let_go();
        assert!(gateway.links.lock().unwrap().is_empty());
        assert!(ask(&gateway, "openaec_call", line).1.contains("being updated"));
    }
}
