//! Hoe een AI bij elke tool komt, en de verbinding ermee.
//!
//! De vaste manier (OpenAEC-Blueprint, docs/opdrachten.md): naast de app staat
//! `<app>-cli`, en `<app>-cli mcp` is zijn MCP-server. Die zoekt zelf of de app
//! openstaat. Een app doet zo mee zodra zijn `cli` in de catalogus staat.
//!
//! Tijdelijk, tot een app zover is, staat in `old` hoe zijn eigen MCP-server te
//! bereiken is: hij praat over stdin en stdout als je hem met een argument start,
//! of de open app luistert op deze computer (127.0.0.1). Gelezen in de code van de
//! releases van december 2026. Een tool die daar niet staat, kan een AI nog niet
//! bereiken: Open Pile Plan Studio schrijft zijn sleutel nergens op, en de andere
//! hebben geen MCP-server in de app. De MCP-server van Open Calc Studio heeft Node
//! nodig; daarom praat de launcher met de poort van de open app zelf (`calc`).

use super::calc;
use super::commands::Commands;
use super::App;
use crate::problem::Problem;
use openaec_command::link::WhenClosed;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Zo lang mag een tool doen over starten. Langer dan de 45 seconden die een
/// `<app>-cli` zelf op zijn app wacht.
pub const START: Duration = Duration::from_secs(60);
/// Zo lang mag een `<app>-cli` doen over zijn lijst met opdrachten.
const LIST: Duration = Duration::from_secs(20);
/// Zo lang krijgt een server zonder venster om zelf te stoppen.
const STOP: Duration = Duration::from_secs(2);
/// Zo lang krijgt een app die al openstaat om een AI binnen te laten.
const ASK: Duration = Duration::from_secs(15);
/// Zo lang na het starten hoort een app er in elk geval te staan.
const SETTLE: Duration = Duration::from_secs(5);
/// Zo lang krijgt een app zonder venster om af te maken waar ze mee bezig is en te bewaren.
const STOP_HEADLESS: Duration = Duration::from_secs(90);
/// Zo lang mag één opdracht duren: een groot model openen of een pdf maken kost tijd.
const CALL: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// `<app>-cli mcp`.
    Cli,
    /// De app zelf, met dit argument.
    Stdio(&'static str),
    /// Ook zo, maar dit is het venster van de app zelf.
    Window(&'static str),
    /// Een eigen programma naast de app, met deze argumenten.
    Beside(&'static str, &'static [&'static str]),
    /// De open app luistert op een poort.
    Http(Endpoint),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Endpoint {
    Planner,
    CalcSheet,
    Pdf,
    Calc,
}

pub fn reach(app: &App) -> Option<Reach> {
    cli(app).map(|_| Reach::Cli).or_else(|| old(app))
}

/// Het programma voor de opdrachtregel dat bij de app hoort. In een AppImage zit
/// het erin, achter `--cli`.
fn cli(app: &App) -> Option<Command> {
    let name = app.cli.as_ref()?;
    if app.exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage")) {
        let mut command = Command::new(&app.exe);
        command.arg("--cli");
        return Some(command);
    }
    let program = app.exe.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then(|| Command::new(program))
}

fn old(app: &App) -> Option<Reach> {
    Some(match app.id.as_str() {
        "open-cad-studio" | "open-pointcloud-studio" | "open-geotechniek-studio" => Reach::Stdio("--mcp"),
        "open-office-studio" => Reach::Window("--mcp-stdio"),
        // In de AppImage zit dit programma erin, waar niets van buiten bij kan.
        "open-bim-suite" if cfg!(windows) && app.exe.with_file_name("suite-cli.exe").is_file() => Reach::Beside("suite-cli.exe", &["mcp"]),
        // Versies van vóór `suite-cli`.
        "open-bim-suite" if cfg!(windows) => Reach::Beside("open-3d-viewer-mcp.exe", &[]),
        "open-planner-studio" => Reach::Http(Endpoint::Planner),
        "open-calculations-studio" => Reach::Http(Endpoint::CalcSheet),
        "open-pdf-studio" => Reach::Http(Endpoint::Pdf),
        "open-calc-studio" => Reach::Http(Endpoint::Calc),
        _ => return None,
    })
}

/// Het programma naast de app dat voor een AI kan draaien.
pub fn helper(app: &App) -> Option<PathBuf> {
    match reach(app)? {
        Reach::Cli => cli(app).map(|c| c.get_program().into()),
        Reach::Beside(program, _) => Some(app.exe.with_file_name(program)),
        _ => None,
    }
}

const CALC_PORT: u16 = 9742;

/// Waar een open app luistert.
#[derive(Debug, PartialEq)]
struct Address {
    port: u16,
    token: Option<String>,
}

impl Endpoint {
    fn find(self) -> Option<Address> {
        self.find_in(&match self {
            Self::Calc => openaec_command::settings_dir("open-calc-studio")?,
            _ => data_dir()?,
        })
    }

    /// De open app, als die nu luistert.
    fn open(self) -> Option<Address> {
        let address = self.find()?;
        let socket = std::net::SocketAddr::from(([127, 0, 0, 1], address.port));
        std::net::TcpStream::connect_timeout(&socket, Duration::from_secs(1)).ok()?;
        Some(address)
    }

    fn find_in(self, data: &Path) -> Option<Address> {
        let read = |path: PathBuf| std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let port = |v: &Value| v.as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p != 0);
        match self {
            // Bestaat alleen als de app openstaat en een AI erbij mag.
            Self::Planner => {
                let file = read(data.join("org.openaec.planner/mcp/runtime.json"))?;
                Some(Address { port: port(&file["port"])?, token: Some(file["token"].as_str()?.into()) })
            }
            Self::CalcSheet => {
                let file = read(data.join("studio.openstructuralcalculation.app/preferences.json"))?;
                if file["mcpAan"] == false {
                    return None;
                }
                Some(Address { port: port(&file["mcpPoort"]).unwrap_or(3879), token: Some(file["mcpToken"].as_str()?.into()) })
            }
            Self::Pdf => Some(Address { port: 9223, token: None }),
            // Bestaat alleen als de app openstaat.
            Self::Calc => {
                let key = std::fs::read_to_string(data.join(format!("api-{CALC_PORT}.key"))).ok()?;
                Some(Address { port: CALC_PORT, token: Some(key.trim().into()) })
            }
        }
    }

    /// Hiermee gestart zet de app zelf haar verbinding voor een AI aan.
    fn flag(self) -> Option<String> {
        match self {
            Self::Planner => flag_in(&openaec_command::settings_dir("planner")?),
            _ => None,
        }
    }

    /// Wat de gebruiker kan doen als de app openstaat maar niet antwoordt.
    fn hint(self) -> &'static str {
        match self {
            Self::Planner => "Ask the user to turn on two settings under Settings > Advanced in Open Planner Studio: Allow MCP connection, and Start bridge automatically.",
            Self::CalcSheet => "Ask the user to turn on the server under Settings > API and AI assistant in Open CalcSheet Studio.",
            Self::Pdf => "Ask the user to turn on the AI connection in the settings of Open PDF Studio.",
            Self::Calc => "Ask the user to close it and open it again, or to update it in the OpenAEC Installer.",
        }
    }
}

/// Een app die dit kan, schrijft bij het starten zelf op hoe.
fn flag_in(settings: &Path) -> Option<String> {
    let file: Value = serde_json::from_slice(&std::fs::read(settings.join("program.json")).ok()?).ok()?;
    file["launchFlag"].as_str().filter(|flag| flag.starts_with("--")).map(String::from)
}

/// De map waar Tauri-apps hun gegevens bewaren.
fn data_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
    }
}

/// De lijst met opdrachten, van een app die hem zonder venster geeft.
pub fn listed(app: &App) -> Option<Commands> {
    let mut command = cli(app)?;
    command.args(["commands", "--json"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    no_console(&mut command);
    let mut child = command.spawn().ok()?;
    let mut output = child.stdout.take()?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = output.read_to_end(&mut text);
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(LIST);
    let _ = child.kill();
    let _ = child.wait();
    Commands::from_cli(app, &text.ok()?)
}

/// Laat een app die zonder venster draait haar werk bewaren en stoppen. Draait ze niet, dan
/// is dat ook goed. Een oudere app kent deze vraag niet (status 2) en heeft er dan ook geen.
pub fn stop_headless(app: &App) -> Result<(), Problem> {
    let Some(mut command) = cli(app) else { return Ok(()) };
    let program = PathBuf::from(command.get_program());
    command.args(["headless", "--stop"]);
    stop_with(command, STOP_HEADLESS)?;
    // Het programma sluit een tel nadat alles bewaard is, en Windows vervangt het eerder niet.
    let until = Instant::now() + STOP;
    while Instant::now() < until && crate::system::is_running(&program) {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn stop_with(mut command: Command, limit: Duration) -> Result<(), Problem> {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    crate::system::own_environment(&mut command);
    no_console(&mut command);
    let mut child = command.spawn().map_err(|e| Problem::failed("headless --stop", e))?;
    let until = Instant::now() + limit;
    loop {
        match child.try_wait().map_err(|e| Problem::failed("headless --stop", e))? {
            Some(status) if matches!(status.code(), Some(0 | 2)) => return Ok(()),
            Some(_) => return Err(Problem::UnsavedInBackground),
            None if Instant::now() >= until => {
                // Alleen de vraag stopt; de app zelf werkt door.
                let _ = child.kill();
                let _ = child.wait();
                return Err(Problem::UnsavedInBackground);
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Is de lijst van deze app te lezen zonder dat er een venster opengaat?
pub fn quiet(app: &App) -> bool {
    match reach(app) {
        Some(Reach::Cli | Reach::Stdio(_) | Reach::Beside(..)) => true,
        Some(Reach::Http(endpoint)) => endpoint.open().is_some(),
        Some(Reach::Window(_)) | None => false,
    }
}

/// Waarom een AI nu niet in deze app kan, met wat de gebruiker eraan kan doen. Een app die
/// dicht is, gaat open zodra dat nodig is.
pub fn refuses(app: &App) -> Option<String> {
    let name = &app.name;
    let open = || crate::system::is_running(&app.exe);
    match reach(app) {
        None => Some(format!("{name} has no AI connection yet.")),
        // De app draait maar één keer: een tweede start geeft alleen een seintje aan het open
        // venster en stopt.
        Some(Reach::Window(_)) if open() => Some(format!("{name} is already open, and an AI can only work in it when the AI opens it. Ask the user to save their work and close {name}, then try again.")),
        // Een app met `flag` laat een AI binnen zodra de launcher erom vraagt, ook als ze al openstaat.
        Some(Reach::Http(endpoint)) if endpoint.open().is_none() && endpoint.flag().is_none() && open() => Some(shut(name, endpoint)),
        _ => None,
    }
}

fn shut(name: &str, endpoint: Endpoint) -> String {
    format!("{name} is open, but it does not let an AI in. {}", endpoint.hint())
}

/// Een open verbinding met de MCP-server van een tool.
pub struct Connection {
    line: Line,
    next: u64,
    /// Er ging iets mis met de verbinding zelf; de volgende vraag maakt een nieuwe.
    lost: bool,
    patience: Duration,
}

enum Line {
    /// `window`: deze server is het venster van de app zelf.
    Stdio { child: Child, input: Option<ChildStdin>, window: bool, output: Receiver<Value> },
    Http { client: reqwest::blocking::Client, url: String, token: Option<String>, session: Option<String> },
    Calc(calc::Calc),
}

/// Sluit de verbinding. Elke server hoort te stoppen als zijn invoer sluit. Een
/// server zonder venster die dat niet doet, wordt beëindigd. Een app met een eigen
/// venster nooit: daar kan de gebruiker onbewaard werk in hebben, en de app vraagt
/// zelf of dat bewaard moet worden.
impl Drop for Connection {
    fn drop(&mut self) {
        if let Line::Stdio { child, input, window, .. } = &mut self.line {
            drop(input.take());
            let until = Instant::now() + STOP;
            while !*window && Instant::now() < until {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if !*window {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

impl Connection {
    /// `closed`: wat er gebeurt als de app dicht is. Een `<app>-cli` leest dat zelf. De
    /// andere kunnen niet zonder venster in hun eigen bestanden werken; die gaan open.
    /// `patience`: zo lang mag de app over haar eerste antwoorden doen.
    pub fn open(app: &App, closed: WhenClosed, patience: Duration) -> Result<Self, String> {
        let name = &app.name;
        if closed == WhenClosed::Error && !matches!(reach(app), Some(Reach::Cli) | None) && !crate::system::is_running(&app.exe) {
            return Err(format!("{name} is closed, and the user wants to open apps themselves. Ask the user to open {name}, then try again."));
        }
        if let Some(why) = refuses(app) {
            return Err(why);
        }
        let line = match reach(app).ok_or("The app is gone.")? {
            Reach::Cli => stdio(cli(app).ok_or("The app is gone.")?.arg("mcp"), name, false)?,
            Reach::Stdio(argument) => stdio(Command::new(&app.exe).arg(argument), name, false)?,
            Reach::Window(argument) => stdio(Command::new(&app.exe).arg(argument), name, true)?,
            Reach::Beside(program, arguments) => stdio(Command::new(app.exe.with_file_name(program)).args(arguments), name, false)?,
            Reach::Http(endpoint) => http(app, endpoint)?,
        };
        let mut connection = Self { line, next: 0, lost: false, patience };
        let hello = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "openaec-installer", "version": env!("CARGO_PKG_VERSION") } });
        connection.request("initialize", hello, patience).map_err(|e| format!("{name} did not answer: {e} Ask the user to close it and open it again, or to update it in the OpenAEC Installer."))?;
        connection.notify("notifications/initialized")?;
        Ok(connection)
    }

    /// Is de app er nog? Een open app op een poort kan intussen gesloten zijn, of
    /// opnieuw gestart met een andere sleutel.
    pub fn alive(&mut self) -> bool {
        match &mut self.line {
            Line::Stdio { child, .. } => matches!(child.try_wait(), Ok(None)) && !self.lost,
            Line::Http { .. } | Line::Calc(_) => !self.lost,
        }
    }

    /// Alle tools van de app, ook als hij ze in delen geeft.
    pub fn tools(&mut self) -> Result<Vec<Value>, String> {
        let mut tools = Vec::new();
        let mut params = json!({});
        loop {
            let mut page = self.request("tools/list", params, self.patience)?;
            if let Value::Array(list) = page["tools"].take() {
                tools.extend(list);
            }
            match page["nextCursor"].as_str() {
                Some(cursor) if tools.len() < 5000 => params = json!({ "cursor": cursor }),
                _ => return Ok(tools),
            }
        }
    }

    pub fn call(&mut self, tool: &str, arguments: &Value) -> Result<Value, String> {
        self.request("tools/call", json!({ "name": tool, "arguments": arguments }), CALL)
    }

    fn request(&mut self, method: &str, params: Value, limit: Duration) -> Result<Value, String> {
        self.next += 1;
        let message = json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
        // Tot er een antwoord is, telt de verbinding als verbroken.
        self.lost = true;
        let mut answer = match &mut self.line {
            Line::Stdio { input, output, .. } => {
                send(input, &message)?;
                let until = Instant::now() + limit;
                loop {
                    match output.recv_timeout(until.saturating_duration_since(Instant::now())) {
                        Ok(answer) if answer["id"] == self.next => break answer,
                        // Een melding, of een antwoord op iets van eerder.
                        Ok(_) => {}
                        Err(RecvTimeoutError::Timeout) => return Err(format!("No answer within {} seconds.", limit.as_secs())),
                        Err(RecvTimeoutError::Disconnected) => return Err("The app closed the connection.".into()),
                    }
                }
            }
            Line::Http { .. } => self.post(&message, limit)?.ok_or("The app gave an empty answer.")?,
            Line::Calc(calc) => json!({ "result": calc.answer(method, &message["params"], limit)? }),
        };
        self.lost = false;
        if let Some(error) = answer.get("error") {
            return Err(error["message"].as_str().map(String::from).unwrap_or_else(|| error.to_string()));
        }
        Ok(answer["result"].take())
    }

    fn notify(&mut self, method: &str) -> Result<(), String> {
        let message = json!({ "jsonrpc": "2.0", "method": method });
        match &mut self.line {
            Line::Stdio { input, .. } => send(input, &message),
            Line::Http { .. } => self.post(&message, START).map(|_| ()),
            Line::Calc(_) => Ok(()),
        }
    }

    fn post(&mut self, message: &Value, limit: Duration) -> Result<Option<Value>, String> {
        let Line::Http { client, url, token, session } = &mut self.line else {
            return Err("No HTTP connection.".into());
        };
        let mut request = client.post(url.as_str()).timeout(limit).header("Accept", "application/json, text/event-stream").json(message);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(session) = session {
            request = request.header("Mcp-Session-Id", session.as_str());
        }
        let response = request.send().map_err(|e| if e.is_timeout() { format!("No answer within {} seconds.", limit.as_secs()) } else { "The app closed the connection.".into() })?;
        if let Some(id) = response.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            *session = Some(id.into());
        }
        let status = response.status();
        let text = response.text().map_err(|_| "The app closed the connection.")?;
        // Een kale fout van de poort (401, 403, 404) is geen antwoord van MCP.
        match answer_in(&text, &message["id"]) {
            Some(answer) => Ok(Some(answer)),
            None if status.is_success() => Ok(None),
            None => Err(format!("The app refused the connection ({status}).")),
        }
    }
}

/// Het antwoord in de tekst van een HTTP-reactie: kale JSON of een reeks events.
fn answer_in(text: &str, id: &Value) -> Option<Value> {
    if let Ok(value @ Value::Object(_)) = serde_json::from_str(text) {
        return Some(value);
    }
    text.lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .filter_map(|data| serde_json::from_str::<Value>(data.trim()).ok())
        .find(|value| value["id"] == *id)
}

fn send(input: &mut Option<ChildStdin>, message: &Value) -> Result<(), String> {
    input.as_mut().and_then(|input| writeln!(input, "{message}").and_then(|_| input.flush()).ok()).ok_or_else(|| "The app closed the connection.".into())
}

/// Op Windows krijgt een programma voor de opdrachtregel anders een zwart venster.
fn no_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn stdio(command: &mut Command, name: &str, window: bool) -> Result<Line, String> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    no_console(command);
    crate::system::own_environment(command);
    let mut child = command.spawn().map_err(|e| format!("{name} did not start: {e}."))?;
    let (input, output) = (child.stdin.take(), child.stdout.take());
    let (Some(input), Some(output)) = (input, output) else {
        return Err(format!("{name} did not start."));
    };
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            let Ok(line) = line else { break };
            // Een app kan ook gewone tekst op stdout zetten; die telt niet mee.
            if let Ok(value) = serde_json::from_str(&line) {
                // Blijf lezen, ook als niemand meer luistert: een app die op een
                // gesloten uitvoer schrijft, kan daarop vastlopen.
                let _ = send.send(value);
            }
        }
    });
    Ok(Line::Stdio { child, input: Some(input), window, output: receive })
}

/// Zoek de open app. Staat hij dicht, dan start hij eerst. Staat hij open zonder verbinding,
/// dan vraagt een tweede start erom.
fn http(app: &App, endpoint: Endpoint) -> Result<Line, String> {
    let mut found = endpoint.open();
    if found.is_none() {
        let limit = if crate::system::is_running(&app.exe) { ASK } else { START };
        let start = |flag: &Option<String>| crate::system::start_with(&app.exe, flag.as_deref().as_slice()).map_err(|e| format!("{} did not start: {e}", app.name));
        let mut flag = endpoint.flag();
        start(&flag)?;
        let since = Instant::now();
        while found.is_none() && since.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(500));
            if since.elapsed() > SETTLE && !crate::system::is_running(&app.exe) {
                return Err(format!("{} was started, but it closed again. It needs the screen of the user; ask them to open it, then try again.", app.name));
            }
            // Wat hij kan, schrijft een app pas op als hij voor het eerst openstaat. Een
            // tweede start komt bij het open venster aan.
            if flag.is_none() {
                flag = endpoint.flag();
                if flag.is_some() {
                    start(&flag)?;
                }
            }
            found = endpoint.open();
        }
    }
    let address = found.ok_or_else(|| shut(&app.name, endpoint))?;
    // Zonder proxy: dit verkeer blijft op deze computer.
    let client = reqwest::blocking::Client::builder().no_proxy().build().map_err(|e| e.to_string())?;
    if endpoint == Endpoint::Calc {
        return Ok(Line::Calc(calc::Calc::new(client, address.port, address.token.unwrap_or_default())));
    }
    Ok(Line::Http { client, url: format!("http://127.0.0.1:{}/mcp", address.port), token: address.token, session: None })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn finds_the_port_and_the_key_of_an_open_app() {
        let dir = tempfile::tempdir().unwrap();
        let put = |path: &str, text: &str| {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        assert_eq!(Endpoint::Planner.find_in(dir.path()), None);
        put("org.openaec.planner/mcp/runtime.json", r#"{"formatVersion":1,"pid":1,"port":3877,"token":"abc","appVersion":"1","startedAt":""}"#);
        assert_eq!(Endpoint::Planner.find_in(dir.path()), Some(Address { port: 3877, token: Some("abc".into()) }));

        let preferences = "studio.openstructuralcalculation.app/preferences.json";
        put(preferences, r#"{"mcpToken":"t"}"#);
        assert_eq!(Endpoint::CalcSheet.find_in(dir.path()), Some(Address { port: 3879, token: Some("t".into()) }));
        put(preferences, r#"{"mcpToken":"t","mcpPoort":4000}"#);
        assert_eq!(Endpoint::CalcSheet.find_in(dir.path()).unwrap().port, 4000);
        put(preferences, r#"{"mcpToken":"t","mcpAan":false}"#);
        assert_eq!(Endpoint::CalcSheet.find_in(dir.path()), None);

        assert_eq!(flag_in(dir.path()), None);
        put("program.json", r#"{"version":1,"program":"/a","launchFlag":"--ai"}"#);
        assert_eq!(flag_in(dir.path()).as_deref(), Some("--ai"));

        assert_eq!(Endpoint::Calc.find_in(dir.path()), None);
        put("api-9742.key", "k\n");
        assert_eq!(Endpoint::Calc.find_in(dir.path()), Some(Address { port: 9742, token: Some("k".into()) }));
    }

    #[cfg(windows)]
    #[test]
    fn finds_the_program_for_an_ai_in_every_version_of_the_suite() {
        let dir = tempfile::tempdir().unwrap();
        let app = App { id: "open-bim-suite".into(), name: "Open BIM Suite".into(), exe: dir.path().join("open-bim-suite.exe"), key: None, cli: None };
        assert_eq!((reach(&app), helper(&app)), (Some(Reach::Beside("open-3d-viewer-mcp.exe", &[])), Some(dir.path().join("open-3d-viewer-mcp.exe"))));
        std::fs::write(dir.path().join("suite-cli.exe"), b"x").unwrap();
        assert_eq!((reach(&app), helper(&app)), (Some(Reach::Beside("suite-cli.exe", &["mcp"])), Some(dir.path().join("suite-cli.exe"))));
    }

    #[test]
    fn reads_json_and_events() {
        assert_eq!(answer_in(r#"{"id":1,"result":{}}"#, &json!(1)), Some(json!({"id":1,"result":{}})));
        let events = "event: message\ndata: {\"method\":\"x\"}\n\ndata: {\"id\":2,\"result\":5}\n\n";
        assert_eq!(answer_in(events, &json!(2)).unwrap()["result"], 5);
        assert_eq!(answer_in("", &json!(1)), None);
        assert_eq!(answer_in("Unauthorized", &json!(1)), None);
    }

    /// Een nagebootste open app: controleert de sleutel en de sessie.
    #[test]
    fn talks_to_an_open_app_over_http() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut head, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    let line = line.to_ascii_lowercase();
                    if let Some(n) = line.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    head += &line;
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let message: Value = serde_json::from_slice(&body).unwrap_or_default();
                let first = message["method"] == "initialize";
                let (status, answer) = if !head.contains("authorization: bearer key") {
                    ("401 Unauthorized", String::new())
                } else if !first && !head.contains("mcp-session-id: s1") {
                    ("400 Bad Request", String::new())
                } else if message.get("id").is_none() {
                    ("202 Accepted", String::new())
                } else {
                    ("200 OK", json!({ "jsonrpc": "2.0", "id": message["id"], "result": { "tools": [{ "name": "a" }] } }).to_string())
                };
                let session = if first { "Mcp-Session-Id: s1\r\n" } else { "" };
                write!(stream, "HTTP/1.1 {status}\r\n{session}Connection: close\r\nContent-Length: {}\r\n\r\n{answer}", answer.len()).unwrap();
            }
        });
        let connect = |token: &str| Connection {
            line: Line::Http { client: reqwest::blocking::Client::builder().no_proxy().build().unwrap(), url: format!("http://127.0.0.1:{port}/mcp"), token: Some(token.into()), session: None },
            next: 0,
            lost: false,
            patience: START,
        };
        let mut good = connect("key");
        good.request("initialize", json!({}), START).unwrap();
        good.notify("notifications/initialized").unwrap();
        assert_eq!(good.tools().unwrap(), [json!({ "name": "a" })]);
        assert!(connect("wrong").request("initialize", json!({}), START).unwrap_err().contains("401"));
    }

    #[cfg(unix)]
    #[test]
    fn stops_a_server_without_a_window_only_when_its_work_is_saved() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let app = App { id: "x".into(), name: "X".into(), exe: dir.path().join("x"), key: None, cli: Some("x-cli".into()) };
        // Zonder eigen programma voor de opdrachtregel valt er niets te stoppen.
        assert_eq!(stop_headless(&app), Ok(()));
        let file = dir.path().join("x-cli");
        for (exit, expected) in [(0, Ok(())), (2, Ok(())), (1, Err(Problem::UnsavedInBackground))] {
            std::fs::write(&file, format!("#!/bin/sh\n[ \"$*\" = 'headless --stop' ] || exit 9\nexit {exit}\n")).unwrap();
            std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
            assert_eq!(stop_headless(&app), expected);
        }
        let mut slow = Command::new("sleep");
        slow.arg("5");
        assert_eq!(stop_with(slow, Duration::from_millis(100)), Err(Problem::UnsavedInBackground));
    }
}
