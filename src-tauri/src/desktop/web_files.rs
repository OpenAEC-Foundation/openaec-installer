//! Een webtool mag niet zelf bij bestanden op de computer. De launcher opent en bewaart ze
//! voor hem: de gebruiker kiest het bestand, en de webtool krijgt alleen de inhoud, de
//! naam en een sleutel om er later weer in te bewaren. Het pad ziet hij nooit.
//!
//! Welke webtool dit gebruikt, en met wat voor bestanden, staat in de catalogus (`files`).
//! De sleutels blijven bewaard, zodat Opslaan na een herstart nog in hetzelfde bestand
//! schrijft. Is dat bestand intussen door iets anders gewijzigd, dan vraagt de launcher
//! eerst waar het heen moet.

use super::texts::text;
use super::Desktop;
use crate::catalog::{self, App, Files as Kinds, Format};
use crate::folders;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

/// Eén bestand tegelijk.
#[derive(Default)]
pub struct Files(Mutex<()>);

#[derive(Serialize, Deserialize)]
struct Bound {
    path: PathBuf,
    /// SHA-256 van wat er het laatst in stond.
    digest: Vec<u8>,
}

#[derive(Debug, Serialize)]
pub struct Opened {
    id: String,
    name: String,
    json: String,
}

#[derive(Debug, Serialize)]
pub struct Saved {
    token: String,
    name: String,
}

struct Registry(PathBuf);

impl Registry {
    fn of(window: &WebviewWindow) -> Result<Self, String> {
        let folder = window.path().app_local_data_dir().map_err(|e| e.to_string())?;
        // Zo heette het toen er één webtool was; daar staan nog sleutels in.
        Ok(Self(folder.join("heatloss-files.json")))
    }

    fn read(&self) -> Result<HashMap<String, Bound>, String> {
        match std::fs::read(&self.0) {
            Ok(text) => serde_json::from_slice(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn remember(&self, token: String, path: &Path, json: &str) -> Result<(), String> {
        let mut files = self.read()?;
        files.retain(|_, file| file.path != path);
        files.insert(token, Bound { path: path.into(), digest: Sha256::digest(json).to_vec() });
        Ok(folders::write(&self.0, &serde_json::to_vec(&files).map_err(|e| e.to_string())?)?)
    }

    fn open(&self, kinds: &Kinds, path: &Path) -> Result<Opened, String> {
        let format = format(kinds, path).ok_or_else(|| format!("{} is not a project.", path.display()))?;
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let token = uuid::Uuid::new_v4().to_string();
        // Bij het bestand van iets anders vraagt Opslaan eerst waar het heen moet.
        if own(format, &json) {
            self.remember(token.clone(), path, &json)?;
        }
        Ok(Opened { id: token, name: name(path), json })
    }

    /// `choose` vraagt de gebruiker om een bestand, met het vorige als voorstel.
    fn save(&self, format: &Format, token: Option<String>, save_as: bool, json: &str, choose: impl FnOnce(Option<&Path>) -> Option<PathBuf>) -> Result<Option<Saved>, String> {
        // Een webtool gaf ooit een stuk van de naam als sleutel. Twee projecten deelden die dan, en
        // het tweede ging over het eerste heen.
        let token = token.filter(|token| uuid::Uuid::parse_str(token).is_ok());
        let files = self.read()?;
        let before = token.as_ref().and_then(|token| files.get(token));
        let untouched = |file: &&Bound| std::fs::read(&file.path).is_ok_and(|now| Sha256::digest(now)[..] == file.digest);
        let path = match before.filter(|file| !save_as && is(format, &file.path)).filter(untouched) {
            Some(file) => file.path.clone(),
            None => match choose(before.map(|file| file.path.as_path())) {
                Some(path) => path,
                None => return Ok(None),
            },
        };
        if !is(format, &path) {
            return Err(format!("The name has to end in .{}.", format.extension));
        }
        folders::write(&path, json.as_bytes())?;
        let token = token.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        self.remember(token.clone(), &path, json)?;
        Ok(Some(Saved { token, name: name(&path) }))
    }
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn is(format: &Format, path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(&format.extension))
}

fn format<'a>(kinds: &'a Kinds, path: &Path) -> Option<&'a Format> {
    kinds.formats.iter().find(|format| is(format, path))
}

/// Is dit een bestand van deze webtool? Meer programma's gebruiken dezelfde extensie, en het
/// bestand van een ander mag hij niet zomaar overschrijven.
fn own(format: &Format, json: &str) -> bool {
    serde_json::from_str::<Value>(json).is_ok_and(|file| file.is_object()) && format.mark.as_ref().is_none_or(|mark| json.contains(&format!("\"{mark}\"")))
}

fn tool(id: &str) -> Result<(&'static App, &'static Kinds), String> {
    let app = catalog::with_files(id).ok_or_else(|| format!("{id} does not work with files."))?;
    Ok((app, app.files.as_ref().ok_or("no files")?))
}

fn dialog(window: &WebviewWindow, desktop: &Desktop, title: &str) -> FileDialogBuilder<tauri::Wry> {
    window.dialog().file().set_parent(window).set_title(text(&desktop.language(), title))
}

#[tauri::command]
pub async fn web_file_open(window: WebviewWindow, desktop: State<'_, Arc<Desktop>>, files: State<'_, Files>, tool_id: String) -> Result<Option<Opened>, String> {
    let (app, kinds) = tool(&tool_id)?;
    let extensions: Vec<&str> = kinds.formats.iter().map(|f| f.extension.as_str()).collect();
    let Some(chosen) = dialog(&window, &desktop, "webFiles.open").add_filter(&app.name, &extensions).blocking_pick_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    let _one = files.0.lock().unwrap_or_else(|e| e.into_inner());
    Registry::of(&window)?.open(kinds, &path).map(Some)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn web_file_save(window: WebviewWindow, desktop: State<'_, Arc<Desktop>>, files: State<'_, Files>, tool_id: String, token: Option<String>, save_as: bool, suggested: String, json: String) -> Result<Option<Saved>, String> {
    let (app, kinds) = tool(&tool_id)?;
    // De inhoud is al gemaakt in de soort die bij de naam hoort.
    let format = format(kinds, Path::new(&suggested)).filter(|format| !suggested.contains(['/', '\\', ':', '\0']) && own(format, &json));
    let format = format.ok_or_else(|| format!("This is not a project of {}.", app.name))?;
    let _one = files.0.lock().unwrap_or_else(|e| e.into_inner());
    Registry::of(&window)?.save(format, token, save_as, &json, |before| {
        let mut dialog = dialog(&window, &desktop, "webFiles.save").add_filter(&app.name, &[&format.extension]).set_file_name(before.filter(|path| is(format, path)).map_or(suggested, name));
        if let Some(folder) = before.and_then(Path::parent) {
            dialog = dialog.set_directory(folder);
        }
        dialog.blocking_save_file()?.into_path().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = r#"{"data":[{"attributes":{"isso51::envelope::v1":{"project":{}}}}]}"#;

    fn heatloss() -> &'static Kinds {
        tool("open-heatloss-studio").unwrap().1
    }

    fn kind(extension: &str) -> &'static Format {
        format(heatloss(), &Path::new("x").with_extension(extension)).unwrap()
    }

    #[test]
    fn saves_again_in_the_same_file_until_the_person_picks_another() {
        let folder = tempfile::tempdir().unwrap();
        let (a, b) = (folder.path().join("a.ifcx"), folder.path().join("b.ifcx"));
        let registry = Registry(folder.path().join("files.json"));
        let ifcx = kind("IFCX");
        let token = registry.save(ifcx, None, true, "1", |_| Some(a.clone())).unwrap().unwrap().token;
        let save = |as_new, text, choice: Option<PathBuf>| registry.save(ifcx, Some(token.clone()), as_new, text, |_| choice);
        assert!(save(false, "2", None).unwrap().is_some());
        // Annuleren, en een bestand van een andere soort.
        assert!(save(true, "3", None).unwrap().is_none());
        assert!(save(true, "3", Some(a.with_extension("exe"))).is_err());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "2");
        assert_eq!(save(true, "4", Some(b.clone())).unwrap().unwrap().name, "b.ifcx");
        save(false, "5", None).unwrap();
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()), ("2".into(), "5".into()));
        // Een naam is geen sleutel: wat zo bewaard is, krijgt een tweede project niet.
        let named = |choice: Option<PathBuf>| registry.save(ifcx, Some("Kerkstraat 12".into()), false, "7", |_| choice).unwrap();
        assert!(named(Some(a.clone())).is_some() && named(None).is_none());
        // Een sleutel die niet bekend is, schrijft nergens zonder dat iemand kiest.
        assert!(registry.save(ifcx, Some("other".into()), false, "6", |before| before.map(Path::to_path_buf)).unwrap().is_none());
    }

    #[test]
    fn does_not_overwrite_what_another_program_changed() {
        let folder = tempfile::tempdir().unwrap();
        let (path, list) = (folder.path().join("a.ifcx"), folder.path().join("files.json"));
        std::fs::write(&path, PROJECT).unwrap();
        let opened = Registry(list.clone()).open(heatloss(), &path).unwrap();
        assert_eq!((opened.name.as_str(), opened.json.as_str()), ("a.ifcx", PROJECT));
        // Na een herstart geldt de sleutel nog.
        let save = |text| Registry(list.clone()).save(kind("ifcx"), Some(opened.id.clone()), false, text, |_| None).unwrap();
        assert!(save("mine").is_some());
        std::fs::write(&path, "theirs").unwrap();
        assert!(save("mine again").is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs");
    }

    #[test]
    fn an_older_file_keeps_its_format_and_a_new_project_is_ifcx() {
        assert_eq!(heatloss().formats[0].extension, "ifcx");
        let folder = tempfile::tempdir().unwrap();
        let registry = Registry(folder.path().join("files.json"));
        for (name, text) in [("a.ifcx", r#"{"data":[]}"#), ("b.ifcenergy", PROJECT), ("c.JSON", r#"{"schema":"isso51-project-v1"}"#)] {
            let path = folder.path().join(name);
            std::fs::write(&path, text).unwrap();
            let id = registry.open(heatloss(), &path).unwrap().id;
            let format = format(heatloss(), &path).unwrap();
            assert_eq!(registry.save(format, Some(id.clone()), false, "new", |_| None).unwrap().unwrap().name, name);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
            // In een andere soort bewaren kan alleen in een ander bestand.
            let other = kind(if name == "a.ifcx" { "json" } else { "ifcx" });
            assert!(registry.save(other, Some(id.clone()), false, "x", |_| None).unwrap().is_none(), "{name}");
            assert!(registry.save(other, Some(id), false, "x", |before| before.map(Path::to_path_buf)).is_err(), "{name}");
        }
    }

    #[test]
    fn a_file_of_another_tool_is_not_taken_over() {
        let folder = tempfile::tempdir().unwrap();
        let registry = Registry(folder.path().join("files.json"));
        for (name, text) in [("energy.ifcenergy", r#"{"data":[{"attributes":{"other":{}}}]}"#), ("package.json", r#"{"name":"x"}"#), ("broken.ifcx", "{")] {
            let path = folder.path().join(name);
            std::fs::write(&path, text).unwrap();
            let opened = registry.open(heatloss(), &path).unwrap();
            let format = format(heatloss(), &path).unwrap();
            assert!(registry.save(format, Some(opened.id), false, "x", |_| None).unwrap().is_none(), "{name}");
        }
        assert!(registry.open(heatloss(), &folder.path().join("a.txt")).is_err());
    }
}
