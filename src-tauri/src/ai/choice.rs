//! De keuze van de gebruiker voor alle tools samen, op één plek waar elke tool haar
//! leest (OpenAEC-Blueprint, docs/opdrachten.md).
//!
//! Alleen de installer schrijft dit bestand. Staat een tool erin, dan telt deze
//! keuze en niet die in de tool zelf. Is de installer weg, dan telt de keuze in de
//! tool weer. Een update haalt de installer heel even weg; een tool gelooft dat pas
//! als het bestand ook tien minuten niet is aangeraakt. Daarom schrijft de
//! installer het opnieuw bij elke start en vlak voor hij zichzelf bijwerkt.

use super::{Settings, Work};
use crate::problem::Problem;
use openaec_command::link::Settings as Choice;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn path() -> Option<PathBuf> {
    Some(openaec_command::settings_dir("launcher")?.join("agents.json"))
}

/// Elke tool die meedoet staat erin, ook als een AI er niet bij mag: een tool die
/// ontbreekt, volgt zijn eigen schakelaar.
fn text(settings: &Settings, launcher: &Path) -> Value {
    let apps: serde_json::Map<String, Value> = settings
        .apps
        .iter()
        .filter_map(|app| {
            let allow = settings.enabled && !settings.blocked.contains(&app.id);
            let key = app.key.clone()?;
            let mut app = json!(settings.work.clone().unwrap_or_default());
            app["allow"] = allow.into();
            // De launcher kan alles zonder venster.
            if key == "launcher" {
                app["whenAppClosed"] = "headless".into();
            }
            Some((key, app))
        })
        .collect();
    json!({ "version": 1, "launcher": launcher, "apps": apps })
}

/// Vanaf nu beslist de launcher over deze apps. Wat de gebruiker eerder in een app koos,
/// blijft gelden, tot hij het hier verandert.
pub fn take_over(settings: &mut Settings, before: &Settings, own: impl Fn(&str) -> Choice) {
    if !settings.chosen {
        return;
    }
    let ours = |id: &str| before.chosen && before.apps.iter().any(|app| app.id == id && app.key.is_some());
    let new: Vec<(String, Choice)> = settings.apps.iter().filter(|app| !ours(&app.id)).filter_map(|app| Some((app.id.clone(), own(app.key.as_deref()?)))).collect();
    for (id, _) in new.iter().filter(|(_, own)| !own.allow) {
        if !settings.blocked.contains(id) {
            settings.blocked.push(id.clone());
        }
    }
    if settings.work.is_none() {
        settings.work = new.into_iter().map(|(_, own)| Work::from(own)).find(|work| *work != Work::default());
    }
}

/// Wat er in de instellingen van de app zelf staat.
pub fn own(key: &str) -> Choice {
    openaec_command::settings_dir(key).map(|folder| Choice::load(&folder)).unwrap_or_default()
}

pub fn write(settings: &Settings) -> Result<(), Problem> {
    match path() {
        Some(path) if settings.chosen => {
            let text = text(settings, &super::own_program()?);
            crate::folders::write(&path, &serde_json::to_vec_pretty(&text).map_err(|e| Problem::unwritable(&path, e))?)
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
    use openaec_command::link::WhenClosed;

    #[test]
    fn says_no_for_every_tool_that_is_off() {
        let app = |id: &str, key: Option<&str>| App { id: id.into(), name: id.into(), exe: "/x".into(), key: key.map(String::from), cli: None };
        let mut settings = Settings { enabled: true, chosen: true, blocked: vec!["b".into()], apps: vec![app("a", Some("planner")), app("b", Some("calc")), app("c", None)], ..Settings::default() };
        let written = text(&settings, Path::new("/launcher"));
        assert_eq!((&written["version"], &written["launcher"]), (&json!(1), &json!("/launcher")));
        assert_eq!((&written["apps"]["planner"]["allow"], &written["apps"]["calc"]["allow"]), (&json!(true), &json!(false)));
        assert_eq!(written["apps"].as_object().unwrap().len(), 2);
        assert_eq!(written["apps"]["planner"]["whenAppClosed"], "launch");
        settings.work = Some(Work { when_app_closed: WhenClosed::Headless, read_folder: "/r".into(), write_folder: String::new() });
        assert_eq!(text(&settings, Path::new("/launcher"))["apps"]["planner"], json!({ "allow": true, "whenAppClosed": "headless", "readFolder": "/r", "writeFolder": "" }));
        settings.enabled = false;
        assert_eq!(text(&settings, Path::new("/launcher"))["apps"]["planner"]["allow"], false);
    }

    #[test]
    fn keeps_what_was_chosen_in_the_apps() {
        let app = |id: &str| App { id: id.into(), name: id.into(), exe: "/x".into(), key: Some(id.into()), cli: None };
        let own = |key: &str| match key {
            "off" => Choice { allow: false, ..Choice::default() },
            "quiet" => Choice { when_app_closed: WhenClosed::Headless, write_folder: "/w".into(), ..Choice::default() },
            _ => Choice::default(),
        };
        let mut settings = Settings { apps: vec![app("a"), app("off"), app("quiet")], ..Settings::default() };
        // Tot de gebruiker hier kiest, verandert er niets.
        let before = settings.clone();
        take_over(&mut settings, &before, own);
        assert_eq!(settings, before);
        (settings.enabled, settings.chosen) = (true, true);
        take_over(&mut settings, &before, own);
        assert_eq!(settings.blocked, ["off"]);
        assert_eq!(settings.work, Some(Work { when_app_closed: WhenClosed::Headless, read_folder: String::new(), write_folder: "/w".into() }));
        // Wat de gebruiker daarna hier kiest, blijft staan.
        let before = settings.clone();
        settings.blocked.clear();
        settings.work = Some(Work::default());
        let chosen = settings.clone();
        take_over(&mut settings, &before, own);
        assert_eq!(settings, chosen);
    }
}
