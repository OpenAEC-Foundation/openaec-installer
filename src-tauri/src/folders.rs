//! Waar de launcher zijn eigen bestanden bewaart.

use crate::problem::Problem;
use std::io::Write;
use std::path::{Path, PathBuf};

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// De map van de launcher: `%LOCALAPPDATA%\OpenAEC\installer` op Windows. Apps zoeken
/// hier `updates.json`, dus deze plek ligt vast.
pub fn state() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?.join("OpenAEC")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/OpenAEC")
    } else {
        var("XDG_STATE_HOME").or_else(|| var("HOME").map(|h| h.join(".local/state")))?.join("openaec")
    };
    Some(base.join("installer"))
}

/// De datamap van Linux (`~/.local/share`), voor apps en hun snelkoppelingen.
#[cfg(target_os = "linux")]
pub fn data() -> Option<PathBuf> {
    var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
}

/// Schrijf een bestand in één keer: wie het leest, ziet het oude of het nieuwe, nooit
/// een half. Een koppeling blijft een koppeling.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), Problem> {
    let path = &path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let error = |e: std::io::Error| Problem::unwritable(path, e);
    let folder = path.parent().ok_or_else(|| Problem::unwritable(path, "no folder"))?;
    std::fs::create_dir_all(folder).map_err(error)?;
    let mut new = tempfile::NamedTempFile::new_in(folder).map_err(error)?;
    if let Ok(old) = std::fs::metadata(path) {
        let _ = new.as_file().set_permissions(old.permissions());
    }
    new.write_all(bytes).and_then(|()| new.as_file().sync_all()).map_err(error)?;
    new.persist(path).map(drop).map_err(|e| error(e.error))
}

/// De launcher zelf, om te starten of te vervangen, ook als dit de opdrachtregel ernaast is.
/// In een AppImage is dat het bestand eromheen: het pad van het draaiende programma
/// verdwijnt zodra de launcher sluit.
pub fn own_program() -> Result<PathBuf, crate::problem::Problem> {
    let own = std::env::current_exe().map_err(|e| crate::problem::Problem::failed("own program", e))?;
    let own = beside(own, Path::is_file);
    Ok(outside(own, var("APPIMAGE").filter(|p| p.is_file()), var("APPDIR")))
}

/// `launcher-cli` staat naast de launcher.
fn beside(own: PathBuf, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let launcher = own.with_file_name(format!("openaec-installer{}", std::env::consts::EXE_SUFFIX));
    let cli = own.file_stem().is_some_and(|name| name.eq_ignore_ascii_case("launcher-cli"));
    if cli && exists(&launcher) { launcher } else { own }
}

/// APPIMAGE telt alleen als dit programma uit die AppImage komt: een andere app die de
/// launcher start, geeft haar eigen APPIMAGE door.
fn outside(own: PathBuf, appimage: Option<PathBuf>, appdir: Option<PathBuf>) -> PathBuf {
    match (appimage, appdir) {
        (Some(appimage), Some(appdir)) if own.starts_with(&appdir) => appimage,
        _ => own,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trusts_its_own_appimage() {
        let path = |own: &str| outside(own.into(), Some("/apps/x.AppImage".into()), Some("/tmp/.mount_x".into()));
        assert_eq!(path("/tmp/.mount_x/usr/bin/openaec-installer"), Path::new("/apps/x.AppImage"));
        assert_eq!(path("/usr/bin/openaec-installer"), Path::new("/usr/bin/openaec-installer"));
    }

    #[test]
    fn the_command_line_is_not_the_launcher() {
        let path = |own: &str| beside(own.into(), |_| true).file_stem().unwrap().to_str().unwrap().to_string();
        assert_eq!([path("/a/launcher-cli"), path("/a/OpenAEC-Installer")], ["openaec-installer", "OpenAEC-Installer"]);
        assert_eq!(beside("/a/launcher-cli".into(), |_| false), Path::new("/a/launcher-cli"));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions_and_links() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let (file, link) = (folder.path().join("a/file"), folder.path().join("link"));
        write(&file, b"old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        write(&link, b"new").unwrap();
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert_eq!((std::fs::read(&file).unwrap(), file.metadata().unwrap().permissions().mode() & 0o777), (b"new".to_vec(), 0o644));
    }
}
