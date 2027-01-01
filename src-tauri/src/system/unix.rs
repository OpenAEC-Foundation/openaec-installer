use crate::problem::Problem;
use crate::setup::Call;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

/// Een eigen groep: anders neemt een signaal aan de launcher de app mee.
pub fn detach(command: &mut Command) {
    command.process_group(0);
}

/// Uit een AppImage wijst een deel van de omgeving naar bibliotheken in die AppImage. Een
/// ander programma, zoals een app uit flatpak, moet die van de computer zelf gebruiken.
pub fn own_environment(command: &mut Command) {
    #[cfg(target_os = "linux")]
    for (name, value) in screen() {
        command.env(name, value);
    }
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

/// Een agent die op de achtergrond draait, geeft geen scherm mee, en dan kan een app niet open.
/// De sessie van de gebruiker weet welk scherm het is.
#[cfg(target_os = "linux")]
fn screen() -> &'static [(String, String)] {
    static SCREEN: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    SCREEN.get_or_init(|| {
        if ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty())) {
            return Vec::new();
        }
        let mut ask = Command::new("systemctl");
        ask.args(["--user", "show-environment"]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
            // SAFETY: leest alleen het nummer van de gebruiker.
            ask.env("XDG_RUNTIME_DIR", format!("/run/user/{}", unsafe { libc::getuid() }));
        }
        ask.output().map(|answer| screen_in(&String::from_utf8_lossy(&answer.stdout))).unwrap_or_default()
    })
}

#[cfg(target_os = "linux")]
fn screen_in(environment: &str) -> Vec<(String, String)> {
    const NAMES: [&str; 7] = ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "DBUS_SESSION_BUS_ADDRESS"];
    // Een waarde met vreemde tekens staat er als `$'…'`; die komt hier niet voor.
    environment.lines().filter_map(|line| line.split_once('=')).filter(|(name, value)| NAMES.contains(name) && !value.starts_with("$'")).map(|(name, value)| (name.into(), value.into())).collect()
}

/// Een lijst paden zonder die in deze map; `None` als er geen in staat.
fn outside(paths: &str, folder: &str) -> Option<String> {
    let kept: Vec<&str> = paths.split(':').filter(|path| !Path::new(path).starts_with(folder)).collect();
    (kept.len() < paths.split(':').count()).then(|| kept.join(":"))
}

/// Wie een AppImage start, geeft haar een pijp mee die ze openhoudt: zolang iemand die heeft,
/// blijft de AppImage geladen. Een programma dat dit start, zoals een app of de nieuwe
/// launcher na een update, hoort hem niet te erven.
pub fn keep_pipes_private() {
    let open = if cfg!(target_os = "linux") { "/proc/self/fd" } else { "/dev/fd" };
    let ids = std::fs::read_dir(open).into_iter().flatten().flatten().filter_map(|file| file.file_name().to_str()?.parse::<i32>().ok());
    for id in ids.filter(|id| *id > 2).collect::<Vec<_>>() {
        // SAFETY: alleen een vlag; een nummer dat intussen dicht is, geeft een fout terug.
        unsafe {
            libc::fcntl(id, libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
}

/// Stop wat het venster tekent, vóór dit programma sluit. Dat draait uit dezelfde AppImage,
/// en die is weg zodra dit programma stopt: dan crasht het midden in het sluiten.
#[cfg(target_os = "linux")]
pub fn stop_window_programs() {
    let own = std::process::id().to_string();
    let drawing = |id: &i32| {
        // `nummer (naam) staat ouder …`, en in de naam kan een haakje staan.
        let about = std::fs::read_to_string(format!("/proc/{id}/stat")).unwrap_or_default();
        about.rsplit_once(") ").is_some_and(|(name, rest)| name.contains("(WebKit") && rest.split(' ').nth(1) == Some(&own))
    };
    let ids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|p| p.file_name().to_str()?.parse::<i32>().ok());
    let ids: Vec<i32> = ids.filter(drawing).collect();
    for id in &ids {
        // SAFETY: een eigen kind, dat zijn nummer houdt tot dit programma ernaar omkijkt.
        unsafe { libc::kill(*id, libc::SIGTERM) };
    }
    let until = Instant::now() + Duration::from_secs(2);
    // Wat gestopt is, heeft geen programma meer, ook als er nog niemand naar omkeek.
    while Instant::now() < until && ids.iter().any(|id| std::fs::read_link(format!("/proc/{id}/exe")).is_ok()) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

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
    fn a_program_does_not_inherit_what_keeps_an_appimage_loaded() {
        let mut ends = [0; 2];
        // SAFETY: twee getallen om in te schrijven, en de pijp blijft open tot het programma stopt.
        assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
        let inherits = || Command::new("sh").arg("-c").arg(format!("test -e /dev/fd/{}", ends[1])).status().unwrap().success();
        assert!(inherits());
        keep_pipes_private();
        assert!(!inherits());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stops_what_draws_the_window_and_nothing_else() {
        let folder = tempfile::tempdir().unwrap();
        let start = |name: &str| {
            let program = folder.path().join(name);
            std::fs::copy("/bin/sleep", &program).unwrap();
            Command::new(program).arg("30").spawn().unwrap()
        };
        let (mut window, mut app) = (start("WebKitWebProcess"), start("een-app"));
        stop_window_programs();
        assert!(window.try_wait().unwrap().is_some());
        assert!(app.try_wait().unwrap().is_none());
        app.kill().unwrap();
        app.wait().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn takes_the_screen_of_the_session() {
        let found = screen_in("HOME=/home/x\nDISPLAY=:0\nXAUTHORITY=/run/user/1000/xauth_a\nWAYLAND_DISPLAY=$'odd'\nSECRET=y\n");
        assert_eq!(found, [("DISPLAY".into(), ":0".into()), ("XAUTHORITY".into(), "/run/user/1000/xauth_a".into())]);
    }

    #[test]
    fn leaves_its_own_appimage_out() {
        assert_eq!(outside("/tmp/m/usr/bin:/usr/bin:/bin", "/tmp/m").as_deref(), Some("/usr/bin:/bin"));
        assert_eq!(outside("/tmp/m/usr/lib/gtk", "/tmp/m").as_deref(), Some(""));
        assert_eq!(outside("/usr/bin:/tmp/more", "/tmp/m"), None);
    }
}
