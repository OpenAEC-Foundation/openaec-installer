//! Op Linux is een app één AppImage in de map van de launcher
//! (`~/.local/share/openaec-installer/apps/<id>`), met een snelkoppeling in het menu.
//! Daar zijn geen beheerdersrechten voor nodig. De versie staat in de bestandsnaam.
//!
//! Een app die er op een andere manier op kwam, vindt hij via het menu.

use super::menu::{self, Entry};
use super::{appimage, Installation, Installed};
use crate::catalog::{self, App};
use crate::problem::Problem;
use crate::setup::{Scope, Setup};
use crate::{folders, version};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub fn scan() -> Installed {
    let Some(data) = folders::data() else { return Installed::new() };
    let entries = menu::entries(&menu::places(&data));
    keep_one_shortcut(&data, &entries);
    refresh_shortcuts(&data);
    scan_in(&data, &entries)
}

/// Zet ook de launcher zelf in het menu, als hij een losse AppImage is. Op Wayland heeft
/// zijn venster anders geen pictogram.
pub fn show_own(own: &Path) {
    if let (true, Some(data)) = (is_appimage(own), folders::data()) {
        let _ = write_own(&data, own);
    }
}

fn write_own(data: &Path, own: &Path) -> std::io::Result<()> {
    let icon = data.join("openaec-installer/icon.png");
    write_new(&icon, include_bytes!("../../icons/icon.png"))?;
    write_new(&data.join("applications/openaec-installer.desktop"), entry(&catalog::launcher().name, own, Some(&icon), "[Desktop Entry]\nStartupWMClass=openaec-installer").as_bytes()).map(|_| ())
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

fn scan_in(data: &Path, entries: &[Entry]) -> Installed {
    catalog::apps()
        .filter_map(|app| {
            // Na een onderbroken update kunnen er twee staan.
            let newest = appimages(&folder(data, app)).into_iter().max_by(|a, b| version::compare(&version_of(a).unwrap_or_default(), &version_of(b).unwrap_or_default()));
            let one = |version, program, setup| Installation { version, program: Some(program), scope: Scope::User, setup, old_name: None, uninstall: None };
            let found = match newest {
                Some(program) => one(version_of(&program), program, Setup::AppImage),
                // Welke versie dat is, weet alleen waar ze vandaan komt.
                None => one(None, elsewhere(app, entries)?, Setup::Elsewhere),
            };
            Some((app.id.clone(), vec![found]))
        })
        .collect()
}

fn elsewhere(app: &App, entries: &[Entry]) -> Option<PathBuf> {
    let names = || [app.name.as_str(), app.in_registry()].into_iter().chain(app.old_names.iter().map(String::as_str));
    entries.iter().filter(|e| names().any(|name| name.eq_ignore_ascii_case(&e.name))).find_map(|e| e.program.clone())
}

/// Sommige apps zetten bij het starten zelf een snelkoppeling neer. Die is van de app, dus
/// dan gaat de onze weg; anders staat ze twee keer in het menu. Na een update wijst die van
/// de app nergens meer heen, en zet `place` de onze weer neer.
fn keep_one_shortcut(data: &Path, entries: &[Entry]) {
    for app in catalog::apps() {
        let (folder, ours) = (folder(data, app), shortcut(data, app));
        if ours.is_file() && entries.iter().any(|e| e.file != ours && e.program.as_ref().is_some_and(|p| p.starts_with(&folder))) {
            let _ = std::fs::remove_file(ours);
        }
    }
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
    read_theirs(data, app, &program);
    let _ = write_shortcut(data, app, &program);
    Ok(())
}

fn remove_in(data: &Path, app: &App) -> Result<(), Problem> {
    let folder = folder(data, app);
    // Ook een snelkoppeling die de app zelf maakte.
    let own: Vec<Entry> = menu::entries(&[data.into()]).into_iter().filter(|e| e.program.as_ref().is_some_and(|p| p.starts_with(&folder))).collect();
    std::fs::remove_dir_all(folder).map_err(|e| Problem::failed("remove", e))?;
    for entry in own {
        let _ = std::fs::remove_file(entry.file);
    }
    let _ = std::fs::remove_file(shortcut(data, app));
    list_file_types(data);
    Ok(())
}

/// De plek in het menu, met het pictogram van de app.
fn write_shortcut(data: &Path, app: &App, program: &Path) -> std::io::Result<()> {
    let mut icon = None;
    if let Some((_, extension, picture)) = LOGOS.iter().find(|(id, ..)| *id == app.id) {
        let path = icon.insert(folder(data, app).join(format!("icon.{extension}")));
        write_new(path, picture)?;
    }
    let theirs = std::fs::read_to_string(theirs(data, app)).unwrap_or_default();
    if write_new(&shortcut(data, app), entry(&app.name, program, icon.as_deref(), &theirs).as_bytes())? {
        list_file_types(data);
    }
    Ok(())
}

/// Welke app welke bestanden opent, lezen veel programma's uit een lijst die het bureaublad
/// niet vanzelf bijwerkt. Zonder dit programma is er ook geen lijst.
fn list_file_types(data: &Path) {
    let mut command = std::process::Command::new("update-desktop-database");
    command.arg("--quiet").arg(data.join("applications"));
    crate::system::own_environment(&mut command);
    let _ = command.status();
}

/// Het menu-item zoals het in de AppImage zit.
fn theirs(data: &Path, app: &App) -> PathBuf {
    folder(data, app).join("app.desktop")
}

/// Lukt het niet, dan blijft er niets staan en kijkt de volgende keer opnieuw.
fn read_theirs(data: &Path, app: &App, program: &Path) {
    let theirs = theirs(data, app);
    let _ = match appimage::entry(program) {
        Some(text) => std::fs::write(theirs, text),
        None => std::fs::remove_file(theirs),
    };
}

/// Een snelkoppeling van een eerdere launcher krijgt wat er sindsdien bij kwam.
fn refresh_shortcuts(data: &Path) {
    for app in catalog::apps().filter(|app| shortcut(data, app).is_file()) {
        if let [program] = appimages(&folder(data, app)).as_slice() {
            // Een eerdere launcher liet een leeg bestand achter als hij niets vond.
            if theirs(data, app).metadata().map_or(true, |file| file.len() == 0) {
                read_theirs(data, app, program);
            }
            let _ = write_shortcut(data, app, program);
        }
    }
}

/// `theirs`: het menu-item van de app zelf. Daaruit komt hoe het venster zichzelf noemt,
/// waaraan het bureaublad ziet welk pictogram erbij hoort, en welke bestanden de app opent.
/// Het pictogram is een heel pad: een naam zoekt het bureaublad op in een lijst die
/// verouderd kan zijn.
fn entry(name: &str, program: &Path, icon: Option<&Path>, theirs: &str) -> String {
    let theirs = |key| menu::field(theirs, key);
    // Op deze plek zet het bureaublad de bestanden neer die de gebruiker opent.
    let files = theirs("Exec").and_then(|exec| exec.split_whitespace().find(|word| ["%f", "%F", "%u", "%U"].contains(word)));
    let mut entry = format!("[Desktop Entry]\nType=Application\nName={name}\nExec=\"{}\"", program.display());
    if let Some(files) = files {
        entry += &format!(" {files}");
    }
    entry += "\nTerminal=false\nCategories=Office;Engineering;\n";
    let icon = icon.map(|icon| icon.display().to_string());
    let more = [("Icon", icon.as_deref()), ("StartupWMClass", theirs("StartupWMClass")), ("MimeType", files.and(theirs("MimeType")))];
    for (key, value) in more.into_iter().filter_map(|(key, value)| Some((key, value?))) {
        entry += &format!("{key}={value}\n");
    }
    entry
}

/// Alleen als er iets anders in komt te staan: het bureaublad leest zijn menu bij elke
/// wijziging opnieuw.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if std::fs::read(path).is_ok_and(|now| now == bytes) {
        return Ok(false);
    }
    std::fs::create_dir_all(path.parent().unwrap_or(path))?;
    std::fs::write(path, bytes).map(|()| true)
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

    fn scan(data: &Path) -> Installed {
        let entries = menu::entries(&[data.into()]);
        keep_one_shortcut(data, &entries);
        scan_in(data, &entries)
    }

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
            scan(data).remove(&app.id).unwrap().remove(0)
        };
        assert!(scan(data).is_empty());
        let old = place("Open Planner Studio_0.9.0_amd64.AppImage");
        assert_eq!(old.version.as_deref(), Some("0.9.0"));
        let program = old.program.unwrap();
        assert_eq!(program.metadata().unwrap().permissions().mode() & 0o111, 0o111);
        // Met aanhalingstekens, want er staan spaties in de naam.
        let entry = || std::fs::read_to_string(shortcut(data, app)).unwrap();
        assert!(entry().contains(&format!("Exec=\"{}\"", program.display())));
        let icon = entry().lines().find_map(|l| l.strip_prefix("Icon=").map(PathBuf::from)).unwrap();
        assert!(icon.metadata().unwrap().len() > 100);
        // Van een eerdere launcher, zonder de naam van het venster.
        std::fs::write(theirs(data, app), "[Desktop Entry]\nStartupWMClass=planner\n").unwrap();
        refresh_shortcuts(data);
        assert!(entry().contains("\nStartupWMClass=planner\n") && entry().contains("Exec="));

        // 0.10 is nieuwer dan 0.9.
        assert_eq!(place("Open Planner Studio_0.10.0_amd64.AppImage").version.as_deref(), Some("0.10.0"));
        assert!(!program.exists() && entry().contains("0.10.0"));

        remove_in(data, app).unwrap();
        assert!(scan(data).is_empty() && !shortcut(data, app).exists());
        assert!(data.join("openaec-installer/apps").is_dir());
    }

    #[test]
    fn an_empty_entry_of_an_earlier_launcher_is_not_kept() {
        let home = tempfile::tempdir().unwrap();
        let (data, app) = (home.path(), catalog::app("open-bim-suite").unwrap());
        let download = data.join("suite_1.0.0_amd64.AppImage");
        std::fs::write(&download, b"x").unwrap();
        place_in(data, app, &download).unwrap();
        assert!(!theirs(data, app).exists());
        std::fs::write(theirs(data, app), "").unwrap();
        refresh_shortcuts(data);
        assert!(!theirs(data, app).exists() && shortcut(data, app).exists());
    }

    #[test]
    fn takes_over_what_the_app_says_about_itself() {
        let ours = |theirs: &str| entry("Open X", Path::new("/a b/X.AppImage"), None, theirs);
        let text = ours("[Desktop Entry]\nName=x\nExec=x %F\nStartupWMClass=org.x\nMimeType=image/vnd.dwg;\n[Desktop Action new]\nExec=y\n");
        assert!(text.contains("Name=Open X\nExec=\"/a b/X.AppImage\" %F\n") && text.contains("\nStartupWMClass=org.x\nMimeType=image/vnd.dwg;\n"));
        // Een app die geen bestand aanneemt, opent er ook geen.
        let text = ours("[Desktop Entry]\nExec=x\nMimeType=application/x;\n");
        assert!(text.contains("X.AppImage\"\n") && !text.contains("MimeType"));
    }

    #[test]
    fn puts_itself_in_the_menu() {
        let home = tempfile::tempdir().unwrap();
        write_own(home.path(), Path::new("/a/Open AEC.AppImage")).unwrap();
        let [own] = &menu::entries(&[home.path().into()])[..] else { panic!() };
        assert_eq!((own.name.as_str(), own.file.file_name().unwrap().to_str()), ("OpenAEC Installer", Some("openaec-installer.desktop")));
        assert!(std::fs::read_to_string(&own.file).unwrap().contains("Exec=\"/a/Open AEC.AppImage\"\n"));
    }

    #[test]
    fn an_app_from_elsewhere_counts_and_a_shortcut_stays_single() {
        let home = tempfile::tempdir().unwrap();
        let data = home.path();
        let app = catalog::app("open-planner-studio").unwrap();
        let theirs = data.join("applications/org.openaec.planner.desktop");
        let entry = |program: &Path| {
            std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
            std::fs::write(&theirs, format!("[Desktop Entry]\nName=Open Planner Studio\nExec=\"{}\"\n", program.display())).unwrap();
        };
        let download = |name: &str| {
            std::fs::write(data.join(name), b"x").unwrap();
            data.join(name)
        };
        let found = || scan(data).remove(&app.id).map(|mut copies| copies.remove(0));

        let own = download("Planner_1.0.0_amd64.AppImage");
        entry(&own);
        assert_eq!(found().map(|i| (i.setup, i.program, i.version)), Some((Setup::Elsewhere, Some(own.clone()), None)));
        std::fs::remove_file(own).unwrap();
        assert_eq!(found(), None);

        // Van de launcher, en daarna zet de app zelf een snelkoppeling neer.
        place_in(data, app, &download("Planner_2.0.0_amd64.AppImage")).unwrap();
        let program = found().unwrap().program.unwrap();
        assert!(shortcut(data, app).exists());
        entry(&program);
        assert_eq!(found().map(|i| i.setup), Some(Setup::AppImage));
        assert!(!shortcut(data, app).exists() && theirs.exists());
        // Na een update wijst die van de app nergens meer heen.
        place_in(data, app, &download("Planner_3.0.0_amd64.AppImage")).unwrap();
        assert_eq!(found().unwrap().version.as_deref(), Some("3.0.0"));
        assert!(shortcut(data, app).exists());

        entry(&found().unwrap().program.unwrap());
        remove_in(data, app).unwrap();
        assert!(found().is_none() && !theirs.exists());
    }
}
