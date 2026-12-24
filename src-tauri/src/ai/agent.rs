//! Een agent verbindt zichzelf met OpenAEC: `launcher-cli connect`.
//!
//! Staat AI nog uit, dan komt de launcher naar voren met de vraag of deze agent de apps
//! mag gebruiken. Pas na een klik van de gebruiker gaat AI aan en komt de verbinding in
//! de instellingen van de agent. Wat er daarna moet gebeuren, staat in het antwoord, in
//! het Engels: een agent leest het.

use super::{clients, now, own_program, Settings, ARGUMENT};
use crate::problem::Problem;
use crate::system;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// Zo lang blijft een vraag staan, en geldt een nee.
const OPEN: u64 = 10 * 60;
/// Zo lang wacht de opdracht op een klik. Een agent geeft een opdracht vaak twee minuten.
const PATIENCE: u64 = 100;
const POLL: Duration = Duration::from_millis(300);
const NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    /// Hoe de agent heet, voor de gebruiker.
    pub name: String,
    /// Waar de verbinding na een ja in komt.
    client: Option<String>,
    at: u64,
    answer: Option<bool>,
}

impl Question {
    fn counts(&self) -> bool {
        now().saturating_sub(self.at) < OPEN
    }

    pub fn is_open(&self) -> bool {
        self.answer.is_none() && self.counts()
    }
}

/// Wat je tegen een agent zegt.
pub fn prompt(server: &Path) -> String {
    let cli = server.with_file_name(format!("launcher-cli{}", std::env::consts::EXE_SUFFIX));
    let (program, arguments) = if cli.is_file() { (cli.as_path(), "connect") } else { (server, "--cli connect") };
    format!("Connect yourself to OpenAEC, the building software on this computer. Run this and follow what it says:\n\"{}\" {arguments}", program.display())
}

/// Welke agent dit programma startte: ze zetten elk een eigen variabele voor hun opdrachten.
pub fn detect() -> Option<&'static str> {
    [("CODEX_THREAD_ID", "codex"), ("CODEX_CI", "codex"), ("GEMINI_CLI", "gemini"), ("CURSOR_AGENT", "cursor"), ("OPENCODE", "opencode"), ("CLAUDECODE", "claude")]
        .into_iter()
        .find(|(name, _)| std::env::var_os(name).is_some())
        .map(|(_, client)| client)
}

/// Vraag de gebruiker of `name` de apps mag gebruiken. De launcher komt ervoor naar voren.
pub fn ask(client: Option<&str>, name: &str) -> Result<(), Problem> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(NAME).collect();
    let name = if name.trim().is_empty() { "AI".into() } else { name.trim().to_string() };
    Settings::change(|s| s.question = Some(Question { name, client: client.map(String::from), at: now(), answer: None }))?;
    system::start_with(&own_program()?, &["--ai"])
}

pub fn answer(allow: bool) -> Result<(), Problem> {
    let mut client = None;
    Settings::change(|s| {
        if let Some(question) = &mut s.question {
            question.answer = Some(allow);
            client = question.client.clone();
        }
        if allow {
            (s.enabled, s.chosen) = (true, true);
        }
    })?;
    // De agent kan intussen gestopt zijn met wachten; de verbinding komt er dan toch.
    client.filter(|_| allow).map_or(Ok(()), |client| clients::connect(&client, true, &own_program()?))
}

/// Wacht tot AI aan mag.
fn allowed(client: Option<&str>, name: &str) -> Result<(), Problem> {
    let settings = Settings::load()?;
    if settings.enabled {
        return Ok(());
    }
    let before = settings.question.filter(|q| q.name == name && q.counts());
    match before.and_then(|q| q.answer) {
        Some(false) => return Err(Problem::NotAllowed),
        _ => ask(client, name)?,
    }
    let until = now() + PATIENCE;
    while now() < until {
        std::thread::sleep(POLL);
        let settings = Settings::load()?;
        if settings.enabled {
            return Ok(());
        }
        if settings.question.is_some_and(|q| q.answer == Some(false)) {
            return Err(Problem::NotAllowed);
        }
    }
    Err(Problem::NotAnswered)
}

/// Verbind deze agent. Kent de launcher hem niet, dan krijgt hij de instelling om zelf toe
/// te voegen.
pub fn connect(agent: Option<&str>) -> Result<Value, Problem> {
    let server = own_program()?;
    if !super::available(&server) {
        return Err(Problem::Failed { detail: "This launcher is a snap, which is closed off from other programs. AI works with the .deb or the AppImage of the launcher.".into() });
    }
    let agent = agent.ok_or_else(|| Problem::Failed {
        detail: format!("Say which program you are: connect NAME, with one of {}. Any other name works too; you then get the setting to add yourself.", clients::ids().join(", ")),
    })?;
    // Zoals hij zichzelf noemt: `Claude Code`, `gemini-cli`.
    let id = agent.to_lowercase().replace(' ', "-");
    let id = if id == "claude-code" { "claude" } else { id.trim_end_matches("-cli") };
    let known = clients::name(id);
    allowed(known.and(Some(id)), known.unwrap_or(agent))?;
    const TOOLS: &str = "you have the tools openaec_apps, openaec_command_search and openaec_command_run. Start with openaec_apps.";
    // De meeste agents zien een nieuwe verbinding pas in een volgende sessie.
    let now = "To go on without a new session, call the same tools with this program: call openaec_apps, call openaec_command_search '{\"search\":\"...\"}' and call openaec_command_run '{\"app\":\"...\",\"commands\":[{\"command\":\"...\",\"params\":{}}]}'. An app that was closed closes again after each call, so put commands that belong together in one call.";
    let by_hand = |why: String| {
        json!({
            "connected": false,
            "why": why,
            "add": { "name": clients::KEY, "command": server, "args": [ARGUMENT] },
            "next": format!("Add this server (stdio) to your own MCP settings and start a new session; then {TOOLS}"),
            "now": now,
        })
    };
    let Some(name) = known else { return Ok(by_hand(format!("The launcher does not know where {agent} keeps its settings."))) };
    match clients::connect(id, true, &server) {
        Ok(()) => Ok(json!({ "connected": true, "program": name, "next": format!("Start a new session of {name}, or restart it; then {TOOLS}"), "now": now })),
        Err(problem @ (Problem::BrokenSettings { .. } | Problem::OwnEntry { .. })) => Ok(by_hand(problem.to_string())),
        Err(problem) => Err(problem),
    }
}
