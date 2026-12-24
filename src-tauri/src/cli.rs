//! `launcher-cli`: de launcher zonder venster. In een AppImage zit hij achter `--cli`.

use crate::ai;
use crate::commands::{self, Session};
use crate::launcher::{Launcher, Who};
use openaec_command::cli::{main, Tool};
use openaec_command::Host;
use serde_json::json;
use std::sync::Arc;

/// Wat deze opdrachtregel meer kan dan die van een gewone app.
const HELP: &str = "

For an AI agent:

  connect [NAME]                        here this connects you to all apps of OpenAEC at once; NAME is the program you
                                        are, and may also be antigravity, opencode, pi or vibe. The user allows it with
                                        one click
  call TOOL [JSON]                      use one tool of that connection right away: openaec_apps,
                                        openaec_command_search or openaec_command_run";

pub fn run(args: impl IntoIterator<Item = String>) -> i32 {
    crate::system::keep_pipes_private();
    let mut args: Vec<String> = args.into_iter().collect();
    // Alles is een opdracht; dit is alleen de korte vorm.
    if args.first().is_some_and(|arg| arg == "connect") && args.len() <= 2 {
        let params = args.get(1).map_or(json!({}), |name| json!({ "client": name }));
        args = vec!["run".into(), "--cmd".into(), format!("ai.connect={params}")];
    }
    if args.first().is_some_and(|arg| arg == "call") {
        return call(args.get(1..).unwrap_or_default());
    }
    let help = args.first().is_none_or(|arg| ["help", "--help", "-h"].contains(&arg.as_str()));
    let exit = main(
        &Tool {
            app: "launcher",
            name: "OpenAEC Installer",
            version: env!("CARGO_PKG_VERSION"),
            commands: commands::list(),
            // De launcher werkt niet met bestanden van de gebruiker.
            headless: |_, file| match file {
                Some(_) => Err("The launcher does not open files.".into()),
                None => Ok(Box::new(Session { launcher: Arc::new(Launcher::new(|| {})), who: Who::Nobody, window: None }) as Box<dyn Host>),
            },
            program: &["openaec-installer"],
        },
        args,
    );
    if help {
        println!("{HELP}");
    }
    exit
}

fn call(args: &[String]) -> i32 {
    let params = match args {
        [_] => Ok(json!({})),
        [_, params] => serde_json::from_str(params).map_err(|e| e.to_string()),
        _ => Err("call takes a tool and its parameters".into()),
    };
    match params.map_err(|e| (2, e)).and_then(|params| ai::call(&args[0], &params).map_err(|e| (1, e))) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err((exit, error)) => {
            eprintln!("error: {error}");
            exit
        }
    }
}
