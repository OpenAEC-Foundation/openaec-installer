//! Native Save As for the hosted Heatloss worksheet. The web page never
//! supplies a path. Only a successful dialog + write creates a reusable target.
use serde::Serialize;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub struct Targets(Mutex<HashMap<String, PathBuf>>);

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
    let dir = path.parent().ok_or("Geen doelmap")?;
    // Write in the destination directory. On failure the previous file survives.
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

impl Targets {
    fn save(
        &self,
        token: Option<String>,
        save_as: bool,
        json: &str,
        choose: impl FnOnce(Option<&Path>) -> Result<Option<PathBuf>, String>,
    ) -> Result<Option<Saved>, String> {
        let old = token
            .as_ref()
            .and_then(|key| self.0.lock().ok()?.get(key).cloned());
        let path = match old {
            Some(ref existing) if !save_as && existing.is_file() => existing.clone(),
            _ => match choose(old.as_deref())? {
                Some(path) => path,
                None => return Ok(None),
            },
        };
        write_project(&path, json)?;
        let token = token
            .filter(|_| old.is_some())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut targets = self.0.lock().map_err(|_| "Opslag niet beschikbaar")?;
        // A second Save As to the same file transfers ownership to that tab.
        targets.retain(|_, other| other != &path);
        targets.insert(token.clone(), path);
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
    let doc: serde_json::Value = serde_json::from_str(&json).map_err(|_| "Ongeldig project")?;
    if !doc["data"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|entry| entry["attributes"]["isso51::envelope::v1"]["project"].is_object())
    }) {
        return Err("Geen Heatloss-project".into());
    }
    drop(doc);
    targets.save(token, save_as, &json, |previous| {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_cancel_and_retarget() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("eerste.ifcenergy");
        let b = dir.path().join("tweede.ifcenergy");
        let targets = Targets::default();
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
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    }

    #[test]
    fn unknown_target_never_writes_without_choice() {
        let targets = Targets::default();
        assert!(targets
            .save(Some("unknown".into()), false, "data", |old| {
                assert!(old.is_none());
                Ok(None)
            })
            .unwrap()
            .is_none());
    }
}
