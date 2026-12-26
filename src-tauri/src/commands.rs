//! Alles wat de launcher kan, als opdracht (OpenAEC-Blueprint, docs/opdrachten.md). Het
//! scherm, de opdrachtregel (`launcher-cli`), een AI en andere programma's gebruiken
//! dezelfde lijst.
//!
//! Welke apps een AI mag gebruiken, staat hier bewust niet bij: dat verandert alleen de
//! gebruiker. `ai.connect` vraagt het hem.

use crate::ai;
use crate::launcher::{Launcher, Next, Who, TEXT_SIZES, THEMES};
use crate::problem::Problem;
use openaec_command::{check, find, Command, Host};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub fn list() -> Vec<Command> {
    let id = || json!({ "type": "string", "description": "The id of the app, as apps.list gives it." });
    let yes = |description: &str| json!({ "type": "boolean", "description": description });
    vec![
        Command::new("apps.list", "All apps of OpenAEC, the most mature first: which are installed, their versions, and which have an update.").keywords(&["software", "tools", "programs", "installed", "version", "updates", "available"]),
        Command::new("apps.check", "Look for new versions now, and give the list of apps.").keywords(&["updates", "refresh", "latest", "release"]),
        Command::new("apps.install", "Install an app, or update it when it is there already. Waits until it is done.").required("id", id()).changes().keywords(&["download", "setup", "get"]),
        Command::new("apps.update", "Update an app, or every app when there is no id. An app that is open is not touched: the person has to save their work and close it first.").param("id", id()).changes().keywords(&["upgrade", "new version", "all"]),
        Command::new("apps.open", "Open an installed app.").required("id", id()).keywords(&["start", "launch", "run"]),
        Command::new("apps.uninstall", "Remove an app from this computer. Files and settings of the person stay.").required("id", id()).changes().keywords(&["remove", "delete"]),
        Command::new("apps.cancel", "Stop a download, or stop waiting for an app to close.").required("id", id()).needs_app().keywords(&["abort", "stop"]),
        Command::new("launcher.update", "Update the OpenAEC Installer itself. It closes and opens again. This works while it runs in the tray; when its window is open, the person updates it with the button there.").needs_app().changes().keywords(&["installer", "self", "upgrade"]),
        Command::new("ai.connect", "Connect an AI program to all apps of OpenAEC. When AI is still off, the launcher asks the user first, and this waits for the answer.")
            .param("client", json!({ "type": "string", "description": "The program, such as claude, codex, cursor or gemini. An agent that runs this itself can often leave it out." }))
            .changes()
            .keywords(&["mcp", "agent", "assistant", "claude", "codex", "register", "server"]),
        Command::new("settings.get", "The theme, text size and language, and how the launcher handles updates.").keywords(&["preferences", "options", "look", "dark mode"]),
        Command::new("settings.set", "Change the theme, text size and language, or how the launcher handles updates. What is left out stays as it is. Apps that support it follow the theme, text size and language of the launcher, unless the person chose something else in the app.")
            .param("theme", json!({ "type": "string", "enum": THEMES }))
            .param("textSize", json!({ "type": "string", "enum": TEXT_SIZES }))
            .param("language", json!({ "type": "string", "description": "A language code such as en or nl, or auto for the language of the computer." }))
            .param("automatic", yes("Update apps by themselves as soon as they are closed."))
            .param("notify", yes("Show a message when there is an update."))
            .param("tray", yes("Keep running in the tray after the window is closed."))
            .changes()
            .keywords(&["preferences", "options", "automatic", "background", "notification", "look", "appearance", "dark mode", "font size"]),
    ]
}

/// Voert opdrachten uit op de kern.
pub struct Session {
    pub launcher: Arc<Launcher>,
    pub who: Who,
    /// `None` op de opdrachtregel.
    pub window: Option<Arc<dyn Window>>,
}

/// Het venster van de launcher, voor als hij zichzelf bijwerkt.
pub trait Window: Send + Sync {
    /// Kan het nu dicht zonder dat er iets verloren gaat, of iemand het kwijt is?
    fn may_close(&self, who: Who) -> Result<(), Problem>;
    fn finish(&self, next: Next);
}

impl Session {
    pub fn run(&self, id: &str, params: &Value) -> Result<Value, Problem> {
        let commands = list();
        find(&commands, id).and_then(|command| check(command, params)).map_err(|detail| Problem::Failed { detail })?;
        let launcher = &self.launcher;
        let app = || params["id"].as_str().unwrap_or_default();
        Ok(match id {
            "apps.list" => {
                launcher.open();
                self.apps()
            }
            "apps.check" => {
                launcher.check_now();
                self.apps()
            }
            "apps.install" => value(launcher.install(app(), self.who)?),
            "apps.update" if params["id"].is_string() => value(launcher.update(app(), self.who)?),
            "apps.update" => {
                launcher.open();
                let result = |done: Result<_, Problem>| done.map_or_else(|problem| json!({ "problem": problem, "message": problem.to_string() }), value);
                launcher.update_all(self.who).into_iter().map(|(id, done)| (id, result(done))).collect::<serde_json::Map<_, _>>().into()
            }
            "apps.open" => {
                launcher.start(app())?;
                Value::Null
            }
            "apps.uninstall" => value(launcher.uninstall(app())?),
            "apps.cancel" => {
                launcher.cancel(app());
                Value::Null
            }
            "launcher.update" => {
                let window = self.window.as_ref().ok_or_else(|| Problem::Failed { detail: "launcher.update needs the open launcher.".into() })?;
                window.finish(launcher.update_self(&|| window.may_close(self.who))?);
                Value::Null
            }
            // Alleen de opdrachtregel weet welke agent hem startte.
            "ai.connect" => ai::connect(params["client"].as_str().or_else(|| ai::detect().filter(|_| self.window.is_none())))?,
            "settings.get" => value(launcher.settings()),
            "settings.set" => value(launcher.set_settings(|settings| {
                let set = |name: &str, to: &mut bool| *to = params[name].as_bool().unwrap_or(*to);
                set("automatic", &mut settings.automatic);
                set("notify", &mut settings.notify);
                set("tray", &mut settings.tray);
                let set = |name: &str, to: &mut String| params[name].as_str().map(|new| *to = new.into());
                set("theme", &mut settings.look.theme);
                set("textSize", &mut settings.look.text_size);
                set("language", &mut settings.look.language);
            })),
            other => return Err(Problem::Failed { detail: format!("{other} is in the list but does nothing.") }),
        })
    }

    /// Wat het scherm toont, zonder wat alleen het scherm nodig heeft.
    fn apps(&self) -> Value {
        let snapshot = self.launcher.snapshot();
        json!({ "apps": snapshot.apps, "checkedAt": snapshot.checked_at, "problem": snapshot.problem.map(|p| p.to_string()) })
    }
}

fn value(from: impl Serialize) -> Value {
    serde_json::to_value(from).unwrap_or_default()
}

impl Host for Session {
    fn execute(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        self.run(id, params).map_err(|problem| problem.to_string())
    }
}
