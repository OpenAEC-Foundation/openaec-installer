use crate::problem::Problem;
use crate::setup::Call;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Een eigen groep: anders neemt een signaal aan de launcher de app mee.
pub fn detach(command: &mut Command) {
    command.process_group(0);
    // Staat de launcher zelf in een AppImage, dan wijzen deze naar zijn eigen map.
    for name in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        command.env_remove(name);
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
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|p| std::fs::read_link(p.path().join("exe")).ok()).any(running)
}
