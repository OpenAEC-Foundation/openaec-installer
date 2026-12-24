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
use crate::catalog::{self, App, Files as Kinds};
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
        let extension = path.extension().unwrap_or_default();
        let project = extension.eq_ignore_ascii_case(&kinds.project);
        if !project && !kinds.also_opens.iter().any(|e| extension.eq_ignore_ascii_case(e)) {
            return Err(format!("{} is not a project.", path.display()));
        }
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let token = uuid::Uuid::new_v4().to_string();
        // Een ander bestand wordt omgezet; Opslaan vraagt dan eerst waar het heen moet.
        if project && own(kinds, &json) {
            self.remember(token.clone(), path, &json)?;
        }
        Ok(Opened { id: token, name: name(path), json })
    }

    /// `choose` vraagt de gebruiker om een bestand, met het vorige als voorstel.
    fn save(&self, kinds: &Kinds, token: Option<String>, save_as: bool, json: &str, choose: impl FnOnce(Option<&Path>) -> Option<PathBuf>) -> Result<Option<Saved>, String> {
        let files = self.read()?;
        let before = token.as_ref().and_then(|token| files.get(token));
        let untouched = |file: &&Bound| std::fs::read(&file.path).is_ok_and(|now| Sha256::digest(now)[..] == file.digest);
        let path = match before.filter(|_| !save_as).filter(untouched) {
            Some(file) => file.path.clone(),
            None => match choose(before.map(|file| file.path.as_path())) {
                Some(path) => path,
                None => return Ok(None),
            },
        };
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(&kinds.project)) {
            return Err(format!("The name has to end in .{}.", kinds.project));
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

/// Is dit een project van deze webtool? Meer tools gebruiken dezelfde extensie, en het
/// bestand van een ander mag hij niet zomaar overschrijven.
fn own(kinds: &Kinds, json: &str) -> bool {
    let Ok(file) = serde_json::from_str::<Value>(json) else { return false };
    let Some(attribute) = &kinds.attribute else { return file.is_object() };
    file["data"].as_array().is_some_and(|data| data.iter().any(|part| part["attributes"][attribute].is_object()))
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
    let extensions: Vec<&str> = std::iter::once(&kinds.project).chain(&kinds.also_opens).map(String::as_str).collect();
    let Some(chosen) = dialog(&window, &desktop, "webFiles.open").add_filter(&app.name, &extensions).blocking_pick_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    let _one = files.0.lock().unwrap_or_else(|e| e.into_inner());
    Registry::of(&window)?.open(kinds, &path).map(Some)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn web_file_save(window: WebviewWindow, desktop: State<'_, Arc<Desktop>>, files: State<'_, Files>, tool_id: String, token: Option<String>, save_as: bool, suggested: String, json: String) -> Result<Option<Saved>, String> {
    let (app, kinds) = tool(&tool_id)?;
    if suggested.contains(['/', '\\', ':', '\0']) || !own(kinds, &json) {
        return Err(format!("This is not a project of {}.", app.name));
    }
    let _one = files.0.lock().unwrap_or_else(|e| e.into_inner());
    Registry::of(&window)?.save(kinds, token, save_as, &json, |before| {
        let mut dialog = dialog(&window, &desktop, "webFiles.save").add_filter(&app.name, &[&kinds.project]).set_file_name(before.map_or(suggested, name));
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

    #[test]
    fn saves_again_in_the_same_file_until_the_person_picks_another() {
        let folder = tempfile::tempdir().unwrap();
        let (a, b) = (folder.path().join("a.ifcenergy"), folder.path().join("b.ifcenergy"));
        let registry = Registry(folder.path().join("files.json"));
        let kinds = heatloss();
        let token = registry.save(kinds, None, true, "1", |_| Some(a.clone())).unwrap().unwrap().token;
        let save = |as_new, text, choice: Option<PathBuf>| registry.save(kinds, Some(token.clone()), as_new, text, |_| choice);
        assert!(save(false, "2", None).unwrap().is_some());
        // Annuleren, en een bestand van een andere soort.
        assert!(save(true, "3", None).unwrap().is_none());
        assert!(save(true, "3", Some(a.with_extension("exe"))).is_err());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "2");
        assert_eq!(save(true, "4", Some(b.clone())).unwrap().unwrap().name, "b.ifcenergy");
        save(false, "5", None).unwrap();
        assert_eq!((std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()), ("2".into(), "5".into()));
        // Een sleutel die niet bekend is, schrijft nergens zonder dat iemand kiest.
        assert!(registry.save(kinds, Some("other".into()), false, "6", |before| before.map(Path::to_path_buf)).unwrap().is_none());
    }

    #[test]
    fn does_not_overwrite_what_another_program_changed() {
        let folder = tempfile::tempdir().unwrap();
        let (path, list) = (folder.path().join("a.ifcenergy"), folder.path().join("files.json"));
        std::fs::write(&path, PROJECT).unwrap();
        let opened = Registry(list.clone()).open(heatloss(), &path).unwrap();
        assert_eq!((opened.name.as_str(), opened.json.as_str()), ("a.ifcenergy", PROJECT));
        // Na een herstart geldt de sleutel nog.
        let save = |text| Registry(list.clone()).save(heatloss(), Some(opened.id.clone()), false, text, |_| None).unwrap();
        assert!(save("mine").is_some());
        std::fs::write(&path, "theirs").unwrap();
        assert!(save("mine again").is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theirs");
    }

    #[test]
    fn a_file_of_another_tool_is_not_taken_over() {
        let folder = tempfile::tempdir().unwrap();
        let registry = Registry(folder.path().join("files.json"));
        for (name, text) in [("energy.ifcenergy", r#"{"data":[{"attributes":{"other":{}}}]}"#), ("old.json", PROJECT)] {
            let path = folder.path().join(name);
            std::fs::write(&path, text).unwrap();
            let opened = registry.open(heatloss(), &path).unwrap();
            assert!(registry.save(heatloss(), Some(opened.id), false, "x", |_| None).unwrap().is_none(), "{name}");
        }
        assert!(registry.open(heatloss(), &folder.path().join("a.txt")).is_err());
    }
}
