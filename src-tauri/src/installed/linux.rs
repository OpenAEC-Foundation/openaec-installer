//! Op Linux is een app één AppImage in de map van de launcher
//! (`~/.local/share/openaec-installer/apps/<id>`), met een snelkoppeling in het menu.
//! Daar zijn geen beheerdersrechten voor nodig. De versie staat in de bestandsnaam.

use super::{Installation, Installed};
use crate::catalog::{self, App};
use crate::problem::Problem;
use crate::setup::{Scope, Setup};
use crate::{folders, version};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub fn scan() -> Installed {
    folders::data().map(|data| scan_in(&data)).unwrap_or_default()
}

/// Zet een AppImage neer als deze app.
pub fn place(app: &App, download: &Path) -> Result<(), Problem> {
    place_in(&data()?, app, download)
}

/// Haal de app weg. Bestanden en instellingen van de gebruiker staan ergens anders.
pub fn remove(app: &App) -> Result<(), Problem> {
    remove_in(&data()?, app)
}

/// Zet de nieuwe launcher op de plek van de draaiende. Dat kan: de draaiende houdt het
/// oude bestand vast tot hij stopt.
pub fn replace(current: &Path, download: &Path) -> Result<(), Problem> {
    executable(download).and_then(|()| move_file(download, current)).map_err(|e| Problem::failed("replace", e))
}

/// De pictogrammen van de apps, uit `build.rs`: (id, extensie, inhoud).
const LOGOS: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/logos.rs"));

fn data() -> Result<PathBuf, Problem> {
    folders::data().ok_or_else(|| Problem::failed("folder", "there is no home folder"))
}

fn folder(data: &Path, app: &App) -> PathBuf {
    data.join("openaec-installer/apps").join(&app.id)
}

fn shortcut(data: &Path, app: &App) -> PathBuf {
    data.join("applications").join(format!("openaec-{}.desktop", app.id))
}

pub fn is_appimage(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
}

fn appimages(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && is_appimage(p)).collect()
}

fn version_of(program: &Path) -> Option<String> {
    version::in_name(program.file_name()?.to_str()?).map(String::from)
}

fn scan_in(data: &Path) -> Installed {
    catalog::apps()
        .filter_map(|app| {
            // Na een onderbroken update kunnen er twee staan.
            let newest = appimages(&folder(data, app)).into_iter().max_by(|a, b| version::compare(&version_of(a).unwrap_or_default(), &version_of(b).unwrap_or_default()))?;
            let one = Installation { version: version_of(&newest), program: Some(newest), scope: Scope::User, setup: Setup::AppImage, old_name: None, uninstall: None };
            Some((app.id.clone(), vec![one]))
        })
        .collect()
}

fn place_in(data: &Path, app: &App, download: &Path) -> Result<(), Problem> {
    let folder = folder(data, app);
    let program = folder.join(download.file_name().unwrap_or_default());
    std::fs::create_dir_all(&folder)
        .and_then(|()| executable(download))
        .and_then(|()| move_file(download, &program))
        .map_err(|e| Problem::failed("install", e))?;
    // Pas als de nieuwe er staat, gaat de oude weg.
    for old in appimages(&folder).into_iter().filter(|p| *p != program) {
        let _ = std::fs::remove_file(old);
    }
    // Zonder snelkoppeling in het menu werkt de app ook.
    let _ = write_shortcut(data, app, &program);
    Ok(())
}

fn remove_in(data: &Path, app: &App) -> Result<(), Problem> {
    std::fs::remove_dir_all(folder(data, app)).map_err(|e| Problem::failed("remove", e))?;
    let _ = std::fs::remove_file(shortcut(data, app));
    Ok(())
}

/// De plek in het menu, met het pictogram van de app.
fn write_shortcut(data: &Path, app: &App, program: &Path) -> std::io::Result<()> {
    let path = shortcut(data, app);
    std::fs::create_dir_all(path.parent().unwrap_or(data))?;
    let mut entry = format!("[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\"\nTerminal=false\nCategories=Office;Engineering;\n", app.name, program.display());
    if let Some((_, extension, picture)) = LOGOS.iter().find(|(id, ..)| *id == app.id) {
        let icon = folder(data, app).join(format!("icon.{extension}"));
        std::fs::write(&icon, picture)?;
        entry += &format!("Icon={}\n", icon.display());
    }
    std::fs::write(path, entry)
}

fn executable(path: &Path) -> std::io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

/// Verplaats, ook naar een andere schijf, zonder dat er ooit een half bestand staat.
fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let part = to.with_extension("part");
    std::fs::copy(from, &part)?;
    std::fs::rename(&part, to)?;
    std::fs::remove_file(from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_updates_and_removes_an_app() {
        let home = tempfile::tempdir().unwrap();
        let data = home.path();
        let app = catalog::app("open-planner-studio").unwrap();
        let place = |name: &str| {
            let download = data.join(name);
            std::fs::write(&download, b"x").unwrap();
            place_in(data, app, &download).unwrap();
            assert!(!download.exists());
            scan_in(data).remove(&app.id).unwrap().remove(0)
        };
        assert!(scan_in(data).is_empty());
        let old = place("Open Planner Studio_0.9.0_amd64.AppImage");
        assert_eq!(old.version.as_deref(), Some("0.9.0"));
        let program = old.program.unwrap();
        assert_eq!(program.metadata().unwrap().permissions().mode() & 0o111, 0o111);
        // Met aanhalingstekens, want er staan spaties in de naam.
        let entry = || std::fs::read_to_string(shortcut(data, app)).unwrap();
        assert!(entry().contains(&format!("Exec=\"{}\"", program.display())));
        let icon = entry().lines().find_map(|l| l.strip_prefix("Icon=").map(PathBuf::from)).unwrap();
        assert!(icon.metadata().unwrap().len() > 100);

        // 0.10 is nieuwer dan 0.9.
        assert_eq!(place("Open Planner Studio_0.10.0_amd64.AppImage").version.as_deref(), Some("0.10.0"));
        assert!(!program.exists() && entry().contains("0.10.0"));

        remove_in(data, app).unwrap();
        assert!(scan_in(data).is_empty() && !shortcut(data, app).exists());
        assert!(data.join("openaec-installer/apps").is_dir());
    }
}
