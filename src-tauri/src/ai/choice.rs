//! De keuze van de gebruiker voor alle tools samen, op één plek waar elke tool haar
//! leest (OpenAEC-Blueprint, docs/opdrachten.md).
//!
//! Alleen de installer schrijft dit bestand. Staat een tool erin, dan telt deze
//! keuze en niet die in de tool zelf. Is de installer weg, dan telt de keuze in de
//! tool weer. Een update haalt de installer heel even weg; een tool gelooft dat pas
//! als het bestand ook tien minuten niet is aangeraakt. Daarom schrijft de
//! installer het opnieuw bij elke start en vlak voor hij zichzelf bijwerkt.

use super::Settings;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        var("APPDATA")?.join("OpenAEC")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/OpenAEC")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))?.join("openaec")
    };
    Some(base.join("launcher/agents.json"))
}

/// Elke tool die meedoet staat erin, ook als een AI er niet bij mag: een tool die
/// ontbreekt, volgt zijn eigen schakelaar.
fn text(settings: &Settings, launcher: &Path) -> Value {
    let apps: serde_json::Map<String, Value> = settings
        .apps
        .iter()
        .filter_map(|app| {
            let allow = settings.enabled && !settings.blocked.contains(&app.id);
            Some((app.key.clone()?, json!({ "allow": allow, "whenAppClosed": "launch", "readFolder": "", "writeFolder": "" })))
        })
        .collect();
    json!({ "version": 1, "launcher": launcher, "apps": apps })
}

pub fn write(settings: &Settings) -> Result<(), String> {
    match path() {
        Some(path) if settings.chosen => {
            let text = text(settings, &super::clients::server_command()?);
            super::clients::write_atomic(&path, &serde_json::to_vec_pretty(&text).map_err(|e| e.to_string())?)
        }
        _ => Ok(()),
    }
}

/// Laat de tools weten dat de installer er is.
pub fn announce() {
    if let Ok(settings) = Settings::load() {
        let _ = write(&settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::App;

    #[test]
    fn says_no_for_every_tool_that_is_off() {
        let app = |id: &str, key: Option<&str>| App { id: id.into(), name: id.into(), exe: "/x".into(), key: key.map(String::from), cli: None };
        let mut settings = Settings { enabled: true, chosen: true, blocked: vec!["b".into()], apps: vec![app("a", Some("planner")), app("b", Some("calc")), app("c", None)], ..Settings::default() };
        let written = text(&settings, Path::new("/launcher"));
        assert_eq!((&written["version"], &written["launcher"]), (&json!(1), &json!("/launcher")));
        assert_eq!((&written["apps"]["planner"]["allow"], &written["apps"]["calc"]["allow"]), (&json!(true), &json!(false)));
        assert_eq!(written["apps"].as_object().unwrap().len(), 2);
        settings.enabled = false;
        assert_eq!(text(&settings, Path::new("/launcher"))["apps"]["planner"]["allow"], false);
    }
}
