//! Programma's op deze computer: starten, erop wachten, en zien of ze openstaan.

use crate::problem::Problem;
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{is_running, keep_pipes_private, own_environment, run};
#[cfg(target_os = "linux")]
pub use unix::stop_window_programs;
#[cfg(windows)]
pub use windows::{is_running, keep_pipes_private, own_environment, run};

/// Start een app, los van de launcher: ze blijft open als de launcher sluit.
pub fn start(program: &Path) -> Result<(), Problem> {
    start_with(program, &[])
}

pub fn start_with(program: &Path, args: &[&str]) -> Result<(), Problem> {
    if !program.is_file() {
        return Err(Problem::ProgramGone);
    }
    let mut command = Command::new(program);
    command.args(args);
    // Een app die schrijft op de uitvoer van een gesloten programma, kan vastlopen.
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    own_environment(&mut command);
    #[cfg(unix)]
    unix::detach(&mut command);
    let mut child = command.spawn().map_err(|e| Problem::failed("start", e))?;
    // Zonder `wait` blijft een gesloten app op Linux als lege regel in de lijst staan.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_a_running_program() {
        assert!(is_running(&std::env::current_exe().unwrap()));
        assert!(!is_running(Path::new(if cfg!(windows) { r"C:\nope\nope.exe" } else { "/bin/nope" })));
        assert_eq!(start(Path::new("/nope")), Err(Problem::ProgramGone));
    }
}
