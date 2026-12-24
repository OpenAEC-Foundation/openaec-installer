//! Hoe de launcher gestart wordt.
//!
//! - `--update <id>`: iemand klikte in die app op Bijwerken. Werk haar bij en open haar
//!   daarna weer.
//! - `--ai`: een AI vraagt of ze de apps mag gebruiken; laat die vraag zien.
//! - `--check`: kijk zonder venster naar nieuwe versies en stop.
//!
//! Er is één launcher tegelijk open. Een tweede start geeft door wat hij wilde en haalt
//! het venster van de eerste naar voren.

use crate::folders;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub update: Option<String>,
    pub check: bool,
    pub ai: bool,
}

impl Request {
    pub fn read(args: impl IntoIterator<Item = String>) -> Self {
        let mut request = Self::default();
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--update" => request.update = args.next_if(|id| !id.starts_with("--")),
                "--check" => request.check = true,
                "--ai" => request.ai = true,
                _ => {}
            }
        }
        request
    }
}

fn passed_on() -> Option<PathBuf> {
    Some(folders::state()?.join("opdracht.json"))
}

/// Wat een tweede start wilde, één keer.
pub fn next() -> Option<Request> {
    let path = passed_on()?;
    let text = std::fs::read(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    serde_json::from_slice(&text).ok()
}

fn pass_on(request: &Request) {
    if let (Some(path), Ok(text)) = (passed_on(), serde_json::to_vec(request)) {
        let _ = folders::write(&path, &text);
    }
}

/// Is dit de enige launcher? Zo niet, dan is de vraag nu doorgegeven.
#[cfg(windows)]
pub fn claim(request: &Request) -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};

    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY: de teksten eindigen op nul en leven langer dan de aanroepen. De mutex blijft
    // bewust open: Windows ruimt hem op als dit programma stopt.
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, wide("Local\\OpenAEC-Installer").as_ptr());
        if mutex.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        pass_on(request);
        // Alleen het programma dat iemand net startte, mag een ander venster naar voren halen.
        let window = FindWindowW(std::ptr::null(), wide("OpenAEC Installer").as_ptr());
        if !window.is_null() {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
    }
    false
}

#[cfg(not(windows))]
static ONLY: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);

/// Is dit de enige launcher? Zo niet, dan is de vraag nu doorgegeven. Lukt het slot niet
/// door iets anders, dan start hij gewoon.
#[cfg(not(windows))]
pub fn claim(request: &Request) -> bool {
    let Some(folder) = folders::state() else { return true };
    let _ = std::fs::create_dir_all(&folder);
    let Ok(file) = std::fs::File::create(folder.join("installer.lock")) else { return true };
    if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
        pass_on(request);
        return false;
    }
    *ONLY.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
    true
}

/// Laat de volgende launcher de enige zijn, vlak voor deze stopt.
pub fn release() {
    #[cfg(not(windows))]
    ONLY.lock().unwrap_or_else(|e| e.into_inner()).take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_arguments() {
        let read = |args: &[&str]| Request::read(args.iter().map(ToString::to_string));
        assert_eq!(read(&["--update", "open-calc-studio"]).update.as_deref(), Some("open-calc-studio"));
        assert_eq!(read(&["--update", "--check"]), Request { check: true, ..Request::default() });
        assert_eq!(read(&["--other"]), Request::default());
    }
}
