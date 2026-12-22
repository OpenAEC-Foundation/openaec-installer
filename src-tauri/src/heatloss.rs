use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct Targets(Mutex<()>);
#[derive(Serialize, Deserialize)]
struct Binding {
    path: PathBuf,
    digest: Vec<u8>,
}
struct Registry(PathBuf);

fn registry(window: &tauri::WebviewWindow) -> Result<Registry, String> {
    let dir = window
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(Registry(dir.join("heatloss-files.json")))
}

#[derive(Serialize)]
pub struct Opened {
    id: String,
    name: String,
    json: String,
}

#[tauri::command]
pub async fn heatloss_open(
    window: tauri::WebviewWindow,
    targets: tauri::State<'_, Targets>,
) -> Result<Option<Opened>, String> {
    let Some(selected) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Heatloss-project openen")
        .add_filter("Heatloss-project", &["ifcenergy", "json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = selected.into_path().map_err(|e| e.to_string())?;
    let _guard = targets.0.lock().map_err(|_| "Opslag niet beschikbaar")?;
    registry(&window)?.open(&path).map(Some)
}

#[derive(Serialize)]
pub struct Saved {
    token: String,
    name: String,
}

fn write_project(path: &Path, json: &str) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ifcenergy"))
    {
        return Err("Kies een bestandsnaam die eindigt op .ifcenergy".into());
    }
    atomic_write(path, json)
}
fn atomic_write(path: &Path, json: &str) -> Result<(), String> {
    let dir = path.parent().ok_or("Geen doelmap")?;
    // Write in the destination directory. On failure the previous file survives.
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

impl Registry {
    fn read(&self) -> Result<HashMap<String, Binding>, String> {
        match std::fs::read(&self.0) {
            Ok(data) => serde_json::from_slice(&data).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn remember(&self, id: String, path: &Path, json: &str) -> Result<(), String> {
        let mut files = self.read()?;
        files.retain(|_, entry| entry.path != path);
        files.insert(
            id,
            Binding {
                path: path.to_owned(),
                digest: Sha256::digest(json.as_bytes()).to_vec(),
            },
        );
        atomic_write(
            &self.0,
            &serde_json::to_string(&files).map_err(|e| e.to_string())?,
        )
    }
    fn open(&self, path: &Path) -> Result<Opened, String> {
        let ext = path.extension().unwrap_or_default();
        let project = ext.eq_ignore_ascii_case("ifcenergy");
        if !project && !ext.eq_ignore_ascii_case("json") {
            return Err("Kies een Heatloss-project".into());
        }
        let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let id = uuid::Uuid::new_v4().to_string();
        // Legacy JSON is imported as a conversion and must keep its original format.
        if project && validate(&json).is_ok() {
            self.remember(id.clone(), path, &json)?;
        }
        Ok(Opened {
            id,
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            json,
        })
    }

    fn save(
        &self,
        token: Option<String>,
        save_as: bool,
        json: &str,
        choose: impl FnOnce(Option<&Path>) -> Result<Option<PathBuf>, String>,
    ) -> Result<Option<Saved>, String> {
        let files = self.read()?;
        let old = token.as_ref().and_then(|key| files.get(key));
        let unchanged = |entry: &Binding| {
            std::fs::read(&entry.path).is_ok_and(|bytes| Sha256::digest(bytes)[..] == entry.digest)
        };
        let path = match old {
            Some(entry) if !save_as && unchanged(entry) => entry.path.clone(),
            _ => match choose(old.map(|entry| entry.path.as_path()))? {
                Some(path) => path,
                None => return Ok(None),
            },
        };
        write_project(&path, json)?;
        let token = token.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        self.remember(token.clone(), &path, json)?;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Ok(Some(Saved { token, name }))
    }
}

#[tauri::command]
pub async fn heatloss_save(
    window: tauri::WebviewWindow,
    targets: tauri::State<'_, Targets>,
    token: Option<String>,
    save_as: bool,
    suggested: String,
    json: String,
) -> Result<Option<Saved>, String> {
    if suggested.contains(['/', '\\', ':', '\0']) || !suggested.ends_with(".ifcenergy") {
        return Err("Ongeldige projectnaam".into());
    }
    validate(&json)?;
    let _guard = targets.0.lock().map_err(|_| "Opslag niet beschikbaar")?;
    registry(&window)?.save(token, save_as, &json, |previous| {
        let mut dialog = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Heatloss-project opslaan als")
            .add_filter("Heatloss-project", &["ifcenergy"]);
        if let Some(dir) = previous.and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let name = previous
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .unwrap_or(&suggested);
        dialog
            .set_file_name(name)
            .blocking_save_file()
            .map(|file| file.into_path().map_err(|e| e.to_string()))
            .transpose()
    })
}

fn validate(json: &str) -> Result<(), String> {
    let doc: serde_json::Value = serde_json::from_str(json).map_err(|_| "Ongeldig project")?;
    if !doc["data"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|entry| entry["attributes"]["isso51::envelope::v1"]["project"].is_object())
    }) {
        return Err("Geen Heatloss-project".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_cancel_and_retarget() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("eerste.ifcenergy");
        let b = dir.path().join("tweede.ifcenergy");
        let targets = Registry(dir.path().join("files.json"));
        let key = targets
            .save(None, true, "1", |_| Ok(Some(a.clone())))
            .unwrap()
            .unwrap()
            .token;
        let save = |value| {
            targets
                .save(Some(key.clone()), false, value, |_| {
                    panic!("unexpected dialog")
                })
                .unwrap()
        };
        save("2");
        assert!(targets
            .save(Some(key.clone()), true, "3", |_| Ok(None))
            .unwrap()
            .is_none());
        assert!(targets
            .save(Some(key.clone()), true, "3", |_| Ok(Some(
                a.with_extension("exe")
            )))
            .is_err());
        save("4");
        targets
            .save(Some(key.clone()), true, "5", |_| Ok(Some(b.clone())))
            .unwrap();
        save("6");
        assert_eq!(std::fs::read_to_string(a).unwrap(), "4");
        assert_eq!(std::fs::read_to_string(b).unwrap(), "6");
        assert_eq!(dir.path().read_dir().unwrap().count(), 3);
    }

    #[test]
    fn unknown_target_never_writes_without_choice() {
        let dir = tempfile::tempdir().unwrap();
        let targets = Registry(dir.path().join("files.json"));
        assert!(targets
            .save(Some("unknown".into()), false, "data", |old| {
                assert!(old.is_none());
                Ok(None)
            })
            .unwrap()
            .is_none());
    }

    #[test]
    fn reopen_across_restart_and_protect_external_edits() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("files.json");
        let path = dir.path().join("first.ifcenergy");
        let json = r#"{"data":[{"attributes":{"isso51::envelope::v1":{"project":{}}}}]}"#;
        std::fs::write(&path, json).unwrap();
        let opened = Registry(file.clone()).open(&path).unwrap();
        assert_eq!(opened.json, json);
        let key = Some(opened.id);
        Registry(file.clone())
            .save(key.clone(), false, "updated", |_| panic!())
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "updated");
        std::fs::write(&path, "external").unwrap();
        assert!(Registry(file)
            .save(key, false, "bad", |_| Ok(None))
            .unwrap()
            .is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
    }
}
