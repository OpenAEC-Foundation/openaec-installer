//! Linux-ondersteuning: AppImages beheren zonder beheerdersrechten.
//!
//! "Installeren" betekent hier: de AppImage in een eigen beheerde map zetten
//! (`~/.local/share/openaec-installer/apps/<tool-id>/`), uitvoerbaar maken en
//! een menu-snelkoppeling (.desktop) aanmaken. Detectie scant diezelfde map en
//! haalt de versie uit de bestandsnaam (bijv. "Open.2D.Studio_0.35.0_amd64
//! .AppImage" → 0.35.0). Zelf-update vervangt de draaiende AppImage via het
//! `$APPIMAGE`-pad dat de AppImage-runtime zet.

use std::path::{Path, PathBuf};

use crate::registry::{InstalledTool, ToolQuery};

/// Basismap voor gebruikersdata volgens XDG (`~/.local/share`).
fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// Map waarin de app geïnstalleerde AppImages beheert, per tool-id.
fn apps_dir() -> Option<PathBuf> {
    Some(data_home()?.join("openaec-installer").join("apps"))
}

/// Alle AppImages in een map (meestal 0 of 1).
fn appimages_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .map(|e| e.eq_ignore_ascii_case("appimage"))
                    .unwrap_or(false)
        })
        .collect()
}

/// Scan de beheerde map op geïnstalleerde tools.
pub fn scan(queries: &[ToolQuery]) -> Vec<InstalledTool> {
    let Some(root) = apps_dir() else {
        return Vec::new();
    };
    scan_in(&root, queries)
}

/// Zelfde scan, maar met een expliciete map. De tests gebruiken deze variant
/// met een eigen tijdelijke map: de omgevingsvariabele die `apps_dir()` leest
/// is procesbreed, en Rust draait tests in threads binnen één proces, dus
/// tests die die variabele zetten zouden elkaar overschrijven.
fn scan_in(root: &Path, queries: &[ToolQuery]) -> Vec<InstalledTool> {
    queries
        .iter()
        .filter_map(|q| {
            let dir = root.join(&q.id);
            // Bij meerdere bestanden (hoort niet, maar kan na een mislukte
            // update) wint de hoogste versie.
            let best = appimages_in(&dir).into_iter().max_by_key(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(crate::github::extract_version)
                    .map(version_key)
                    .unwrap_or_default()
            })?;
            let version = best
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(crate::github::extract_version);
            Some(InstalledTool {
                id: q.id.clone(),
                display_name: q.display_name.clone(),
                version,
                exe_path: Some(best.to_string_lossy().into_owned()),
                scope: Some("user"),
                kind: Some("appimage"),
                copies: Vec::new(),
                legacy_name: None,
                legacy_uninstall: None,
            })
        })
        .collect()
}

/// Sorteersleutel voor versies: "0.35.0" → [0, 35, 0].
fn version_key(v: String) -> Vec<u64> {
    v.split('.').filter_map(|p| p.parse().ok()).collect()
}

/// Verplaats een bestand, met kopie-fallback voor over bestandssysteemgrenzen
/// heen (temp is vaak tmpfs). De kopie gaat via een `.part`-bestand en een
/// rename, zodat het doel nooit half geschreven is.
fn move_file(src: &Path, target: &Path) -> Result<(), String> {
    if std::fs::rename(src, target).is_ok() {
        return Ok(());
    }
    let part = target.with_extension("part");
    std::fs::copy(src, &part).map_err(|e| format!("kopiëren: {e}"))?;
    std::fs::rename(&part, target).map_err(|e| format!("verplaatsen: {e}"))?;
    let _ = std::fs::remove_file(src);
    Ok(())
}

fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("uitvoerbaar maken: {e}"))
}

/// Plaats een gedownloade AppImage in de beheerde map en maak een
/// menu-snelkoppeling. Oude versies van dezelfde tool worden opgeruimd.
pub fn install_appimage(id: &str, display_name: &str, downloaded: &Path) -> Result<(), String> {
    let data = data_home().ok_or("thuismap niet gevonden")?;
    install_appimage_in(&data, id, display_name, downloaded)
}

/// Zelfde installatie, maar met een expliciete datamap — zie `scan_in`.
fn install_appimage_in(
    data_home: &Path,
    id: &str,
    display_name: &str,
    downloaded: &Path,
) -> Result<(), String> {
    let dir = data_home.join("openaec-installer").join("apps").join(id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("appmap: {e}"))?;

    for old in appimages_in(&dir) {
        let _ = std::fs::remove_file(old);
    }

    let file_name = downloaded.file_name().ok_or("ongeldige bestandsnaam")?;
    let target = dir.join(file_name);
    move_file(downloaded, &target)?;
    make_executable(&target)?;

    // Snelkoppeling is nuttig maar niet essentieel — een fout hier mag de
    // installatie niet laten mislukken.
    let _ = write_desktop_entry(data_home, id, display_name, &target);
    Ok(())
}

/// Schrijf `~/.local/share/applications/openaec-<id>.desktop`, zodat de tool
/// ook in het applicatiemenu verschijnt. Wordt bij elke (her)installatie
/// overschreven zodat het pad naar de nieuwste versie wijst.
fn write_desktop_entry(
    data_home: &Path,
    id: &str,
    display_name: &str,
    appimage: &Path,
) -> Result<(), String> {
    let apps = data_home.join("applications");
    std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\"\nTerminal=false\nCategories=Office;Engineering;\nComment=Geïnstalleerd door OpenAEC Installer\n",
        display_name,
        appimage.display(),
    );
    std::fs::write(apps.join(format!("openaec-{id}.desktop")), entry).map_err(|e| e.to_string())
}

/// Vervang de draaiende AppImage door de nieuwe versie. De AppImage-runtime
/// zet `$APPIMAGE` naar het pad van het draaiende bestand; een rename eroverheen
/// is veilig (de gemounte image blijft via de open inode beschikbaar).
pub fn self_update(downloaded: &Path) -> Result<(), String> {
    let current = std::env::var("APPIMAGE").map_err(|_| {
        "Zelf bijwerken kan alleen vanuit de AppImage-versie — download de nieuwe versie via GitHub."
            .to_string()
    })?;
    make_executable(downloaded)?;
    move_file(downloaded, Path::new(&current))
}

const IFCX_DESKTOP: &str = "openaec-installer-ifcx.desktop";

/// Het bestandstype `.ifcx`. Zonder dit is een `.ifcx` voor de bestandsbeheerder
/// gewoon JSON.
const IFCX_MIME: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-ifcx">
    <comment>IFCX</comment>
    <sub-class-of type="application/json"/>
    <glob pattern="*.ifcx" weight="60"/>
  </mime-type>
</mime-info>
"#;

/// Laat een dubbelklik op een `.ifcx` de installer openen. Dit gebeurt bij het
/// starten, omdat een AppImage geen installatie heeft. Alleen de eerste keer wordt
/// de installer het standaardprogramma: kiest de gebruiker daarna iets anders,
/// dan blijft dat zo.
pub fn register_ifcx() {
    // Een ontwikkelversie en de snap (die mag hier niet schrijven) doen niet mee.
    if cfg!(debug_assertions) || std::env::var_os("SNAP").is_some() {
        return;
    }
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok());
    let (Some(data), Some(exe)) = (data_home(), exe) else { return };
    std::thread::spawn(move || {
        let Ok(Some(first)) = write_ifcx_files(&data, &exe) else { return };
        let run = |program: &str, args: &[&std::ffi::OsStr]| {
            let _ = std::process::Command::new(program)
                .args(args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        };
        run("update-mime-database", &[data.join("mime").as_os_str()]);
        run("update-desktop-database", &[data.join("applications").as_os_str()]);
        if first {
            run("xdg-mime", &["default".as_ref(), IFCX_DESKTOP.as_ref(), "application/x-ifcx".as_ref()]);
        }
    });
}

/// Schrijf het bestandstype en de koppeling. `None`: alles stond er al zo.
/// `Some(true)`: de koppeling is nieuw.
fn write_ifcx_files(data_home: &Path, exe: &Path) -> std::io::Result<Option<bool>> {
    let desktop = data_home.join("applications").join(IFCX_DESKTOP);
    let first = !desktop.exists();
    let files = [
        (data_home.join("mime/packages/openaec-ifcx.xml"), IFCX_MIME.to_string()),
        (desktop, ifcx_desktop_entry(exe)),
    ];
    let mut changed = false;
    for (path, text) in files {
        if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
            continue;
        }
        std::fs::create_dir_all(path.parent().unwrap_or(data_home))?;
        std::fs::write(&path, text)?;
        changed = true;
    }
    Ok(changed.then_some(first))
}

fn ifcx_desktop_entry(exe: &Path) -> String {
    // In een aangehaalde Exec-waarde zijn deze tekens bijzonder, en `%` altijd.
    let mut quoted = String::new();
    for c in exe.to_string_lossy().chars() {
        match c {
            '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
            '\\' => quoted.push_str(r"\\\\"),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=OpenAEC Installer\nExec=\"{quoted}\" %f\nIcon=openaec-installer\nTerminal=false\nNoDisplay=true\nMimeType=application/x-ifcx;\n"
    )
}

/// Start een geïnstalleerde AppImage als losstaand programma.
pub fn launch(exe_path: &str, file: Option<&str>) -> Result<(), String> {
    let path = Path::new(exe_path);
    if !path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("appimage"))
        .unwrap_or(false)
        || !path.exists()
    {
        return Err("Programma niet gevonden.".into());
    }
    let mut cmd = std::process::Command::new(path);
    cmd.args(file);
    if let Some(parent) = path.parent() {
        cmd.current_dir(parent);
    }
    // Losgekoppelde uitvoer: anders schrijft de gestarte tool zijn logregels in
    // de uitvoer van de installer en blijft hij aan diens pijpen hangen.
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    // Eigen procesgroep. Zonder dit staat de tool in de procesgroep van de
    // installer en sleept het afsluiten daarvan (een signaal naar de hele
    // groep) elke gestarte tool mee — de tool verdwijnt dan zomaar van het
    // scherm. Een gestarte tool hoort de installer te overleven.
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);

    let mut child = cmd.spawn().map_err(|e| format!("starten: {e}"))?;

    // De gestarte tool opruimen zodra de gebruiker hem sluit. Zonder wait()
    // blijft elk afgesloten programma als zombieproces in de procestabel staan
    // zolang de installer draait.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_key_orders_numerically() {
        // 0.10.0 hoort ná 0.9.0 (numeriek, niet lexicografisch).
        assert!(version_key("0.10.0".into()) > version_key("0.9.0".into()));
        assert!(version_key("2026.7.10".into()) > version_key("2026.7.9".into()));
    }

    /// Eigen tijdelijke datamap per test, zodat parallel draaiende tests
    /// elkaar niet in de weg zitten.
    fn temp_home(naam: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("openaec-test-{}-{naam}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        tmp
    }

    #[test]
    fn ifcx_files_are_written_once_and_follow_the_installer() {
        let tmp = temp_home("ifcx");
        assert_eq!(write_ifcx_files(&tmp, Path::new("/opt/a b/Installer.AppImage")).unwrap(), Some(true));
        assert_eq!(write_ifcx_files(&tmp, Path::new("/opt/a b/Installer.AppImage")).unwrap(), None);
        // Verhuisde de AppImage, dan volgt de koppeling, zonder opnieuw de standaard te worden.
        assert_eq!(write_ifcx_files(&tmp, Path::new("/opt/100%/Installer.AppImage")).unwrap(), Some(false));
        let entry = std::fs::read_to_string(tmp.join("applications").join(IFCX_DESKTOP)).unwrap();
        assert!(entry.contains("Exec=\"/opt/100%%/Installer.AppImage\" %f\n"), "{entry}");
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn launch_passes_the_file_as_one_argument() {
        let tmp = temp_home("launch");
        let app = tmp.join("Tool.AppImage");
        std::fs::write(&app, "#!/bin/sh\nprintf '%s|' \"$#\" \"$1\" > out.tmp && mv out.tmp out\n").unwrap();
        make_executable(&app).unwrap();
        let file = tmp.join("Mijn plan & $x.ifcx");
        launch(app.to_str().unwrap(), file.to_str()).unwrap();
        let out = tmp.join("out");
        for _ in 0..200 {
            if out.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(std::fs::read_to_string(out).unwrap(), format!("1|{}|", file.display()));
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    fn apps_root(home: &Path) -> PathBuf {
        home.join("openaec-installer").join("apps")
    }

    #[test]
    fn handles_appimage_names_with_spaces() {
        // Een productName met spaties levert een asset met spaties op. Dat mag
        // niet stuklopen op het pad in de menu-snelkoppeling.
        let tmp = temp_home("spaces");

        let download = tmp.join("Open 3D Studio_0.8.0_amd64.AppImage");
        std::fs::write(&download, b"fake").unwrap();
        install_appimage_in(&tmp, "open-3d-studio", "Open 3D Studio", &download).unwrap();

        let found = scan_in(&apps_root(&tmp), &[ToolQuery {
            id: "open-3d-studio".into(),
            display_name: "Open 3D Studio".into(),
            exe_name: None,
            legacy_names: Vec::new(),
        }]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version.as_deref(), Some("0.8.0"));

        // Het pad in de snelkoppeling staat tussen aanhalingstekens, anders
        // breekt de spatie het Exec-veld op in losse argumenten.
        let entry =
            std::fs::read_to_string(tmp.join("applications/openaec-open-3d-studio.desktop")).unwrap();
        let exec = entry.lines().find(|l| l.starts_with("Exec=")).unwrap();
        assert!(exec.contains("\"") && exec.contains("Open 3D Studio_0.8.0"), "{exec}");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn install_scan_and_update_roundtrip() {
        // Eigen datamap zodat de test nooit in de echte gebruikersmap schrijft.
        let tmp = temp_home("roundtrip");

        let download = tmp.join("Open.2D.Studio_0.35.0_amd64.AppImage");
        std::fs::write(&download, b"fake").unwrap();
        install_appimage_in(&tmp, "open-2d-studio", "Open 2D Studio", &download).unwrap();

        let queries = vec![ToolQuery {
            id: "open-2d-studio".into(),
            display_name: "Open 2D Studio".into(),
            exe_name: None,
            legacy_names: Vec::new(),
        }];
        let found = scan_in(&apps_root(&tmp), &queries);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].version.as_deref(), Some("0.35.0"));
        let exe = found[0].exe_path.clone().unwrap();
        assert!(Path::new(&exe).exists());

        // Update: nieuwe versie vervangt de oude, ook in de detectie.
        let newer = tmp.join("Open.2D.Studio_0.36.0_amd64.AppImage");
        std::fs::write(&newer, b"fake2").unwrap();
        install_appimage_in(&tmp, "open-2d-studio", "Open 2D Studio", &newer).unwrap();
        let found = scan_in(&apps_root(&tmp), &queries);
        assert_eq!(found[0].version.as_deref(), Some("0.36.0"));
        assert!(!Path::new(&exe).exists(), "oude versie is opgeruimd");

        // Snelkoppeling wijst naar de nieuwe versie.
        let desktop = tmp.join("applications/openaec-open-2d-studio.desktop");
        let entry = std::fs::read_to_string(desktop).unwrap();
        assert!(entry.contains("0.36.0"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
