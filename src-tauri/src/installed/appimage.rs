//! Wat een AppImage over zichzelf zegt, in het menu-item dat erin zit.

use std::path::Path;
use std::process::{Command, Stdio};

/// Het menu-item uit deze AppImage. Alleen dat ene bestand wordt uitgepakt, en de app
/// start niet.
pub fn entry(program: &Path) -> Option<String> {
    use std::io::Read;
    // Een ander programma zou bij deze vraag gewoon starten.
    let mut head = [0; 11];
    std::fs::File::open(program).ok()?.read_exact(&mut head).ok()?;
    if &head[8..] != b"AI\x02" {
        return None;
    }
    let folder = tempfile::tempdir().ok()?;
    // Bovenin staat meestal alleen een verwijzing naar de eerste plek, maar soms het
    // bestand zelf.
    ["usr/share/applications", ""].into_iter().find_map(|place| {
        let mut command = Command::new(program);
        command.arg("--appimage-extract").arg(Path::new(place).join("*.desktop")).current_dir(folder.path());
        crate::system::own_environment(&mut command);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().ok()?;
        let files = std::fs::read_dir(folder.path().join("squashfs-root").join(place)).ok()?;
        files.flatten().map(|file| file.path()).filter(|file| file.extension().is_some_and(|e| e == "desktop")).find_map(|file| std::fs::read_to_string(file).ok())
    })
}
