use crate::problem::Problem;
use crate::setup::Call;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Een eigen groep: anders neemt een signaal aan de launcher de app mee.
pub fn detach(command: &mut Command) {
    command.process_group(0);
}

/// Uit een AppImage wijst een deel van de omgeving naar bibliotheken in die AppImage. Een
/// ander programma, zoals een app uit flatpak, moet die van de computer zelf gebruiken.
pub fn own_environment(command: &mut Command) {
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
    let Some(inside) = std::env::var("APPDIR").ok().filter(|dir| dir.len() > 1) else { return };
    for (name, value) in std::env::vars_os() {
        match value.to_str().and_then(|value| outside(value, &inside)) {
            Some(rest) if rest.is_empty() => command.env_remove(name),
            Some(rest) => command.env(name, rest),
            None => continue,
        };
    }
}

/// Een lijst paden zonder die in deze map; `None` als er geen in staat.
fn outside(paths: &str, folder: &str) -> Option<String> {
    let kept: Vec<&str> = paths.split(':').filter(|path| !Path::new(path).starts_with(folder)).collect();
    (kept.len() < paths.split(':').count()).then(|| kept.join(":"))
}

/// Alleen op Windows erft een programma meer dan je het geeft.
pub fn keep_pipes_private() {}

pub fn run(call: &Call) -> Result<u32, Problem> {
    let status = Command::new(&call.program).args(&call.args).status().map_err(|e| Problem::failed("setup", e))?;
    Ok(status.code().map_or(u32::MAX, |code| code as u32))
}

pub fn is_running(program: &Path) -> bool {
    let Ok(program) = program.canonicalize() else { return false };
    let running = |exe: PathBuf| {
        // Zo heet een bestand dat vervangen is terwijl het draaide.
        let exe = exe.to_str().and_then(|p| p.strip_suffix(" (deleted)")).map_or(exe.clone(), PathBuf::from);
        // Elke AppImage heeft een eigen map; een oudere versie die nog openstaat, telt ook.
        let same_app = || program.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage")) && exe.extension() == program.extension() && exe.parent() == program.parent();
        exe == program || same_app()
    };
    programs().any(running)
}

/// Het bestand van elk programma dat nu draait.
#[cfg(not(target_os = "macos"))]
fn programs() -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|p| std::fs::read_link(p.path().join("exe")).ok())
}

#[cfg(target_os = "macos")]
fn programs() -> impl Iterator<Item = PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    // Zonder plek om in te schrijven zegt hij hoeveel het er zijn; er kunnen er net bij komen.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) }.max(0) as usize + 64;
    let mut ids = vec![0 as libc::pid_t; count];
    let found = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), std::mem::size_of_val(&ids[..]) as libc::c_int) };
    ids.truncate(found.max(0) as usize);
    ids.into_iter().filter_map(|id| {
        let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let length = unsafe { libc::proc_pidpath(id, path.as_mut_ptr().cast(), path.len() as u32) };
        path.truncate(usize::try_from(length).ok().filter(|n| *n > 0)?);
        Some(PathBuf::from(std::ffi::OsString::from_vec(path)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_its_own_appimage_out() {
        assert_eq!(outside("/tmp/m/usr/bin:/usr/bin:/bin", "/tmp/m").as_deref(), Some("/usr/bin:/bin"));
        assert_eq!(outside("/tmp/m/usr/lib/gtk", "/tmp/m").as_deref(), Some(""));
        assert_eq!(outside("/usr/bin:/tmp/more", "/tmp/m"), None);
    }
}
