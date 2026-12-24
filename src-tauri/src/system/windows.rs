use crate::problem::Problem;
use crate::setup::{join, Call};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED, ERROR_ELEVATION_REQUIRED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, INFINITE, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Alleen bij een AppImage wijst de omgeving naar het programma zelf.
pub fn own_environment(_: &mut Command) {}

/// Elk programma dat dit start, erft ook de pijpen naar wie dit zelf startte, zoals een
/// agent die de uitvoer leest. Een programma dat openblijft, houdt die dan vast.
pub fn keep_pipes_private() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: alleen een vlag op de eigen handles; een ongeldige handle geeft een fout terug.
        unsafe {
            SetHandleInformation(GetStdHandle(id), HANDLE_FLAG_INHERIT, 0);
        }
    }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Vergelijkt op het bestand zelf. Een app die via haar korte pad gestart is
/// (`OPENPL~1\OPEN-P~1.EXE`), heeft een andere naam en een ander pad, en is toch dezelfde.
pub fn is_running(program: &Path) -> bool {
    let whole = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().to_lowercase();
    let wanted = whole(program);
    let name = |path: &str| path.rsplit('\\').next().unwrap_or(path).to_lowercase();
    let names = [name(&wanted), name(&program.to_string_lossy())];
    processes().into_iter().any(|(id, running)| match path_of(id) {
        Some(path) => whole(&path) == wanted,
        // Van een proces met meer rechten is het pad soms niet op te vragen. Dan telt de
        // naam: liever te lang wachten dan een app met open werk laten afsluiten.
        None => names.contains(&running.to_lowercase()),
    })
}

fn processes() -> Vec<(u32, String)> {
    let mut found = Vec::new();
    // SAFETY: de structuur heeft haar eigen grootte, en de momentopname gaat na afloop dicht.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list, &mut entry) != 0;
        while more {
            let length = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            found.push((entry.th32ProcessID, String::from_utf16_lossy(&entry.szExeFile[..length])));
            more = Process32NextW(list, &mut entry) != 0;
        }
        CloseHandle(list);
    }
    found
}

fn path_of(process: u32) -> Option<PathBuf> {
    // SAFETY: de buffer is zo lang als `length` zegt, en het proces gaat na afloop dicht.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let mut path = [0u16; 32_768];
        let mut length = path.len() as u32;
        let known = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length) != 0;
        CloseHandle(handle);
        known.then(|| PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
    }
}

/// Start een setup en wacht tot hij klaar is. Alleen een setup die beheerdersrechten
/// nodig heeft, gaat via Windows zelf: dat vraagt de gebruiker om toestemming.
pub fn run(call: &Call) -> Result<u32, Problem> {
    // Wat een setup zegt, hoort niet tussen de antwoorden van `launcher-cli`.
    match Command::new(&call.program).args(&call.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(status) => Ok(status.code().map_or(u32::MAX, |code| code as u32)),
        Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED as i32) => run_as_admin(call),
        Err(e) => Err(Problem::failed("setup", e)),
    }
}

fn run_as_admin(call: &Call) -> Result<u32, Problem> {
    let (program, args) = (wide(&call.program), wide(join(&call.args)));
    // SAFETY: beide teksten eindigen op nul en leven langer dan de aanroep; het proces gaat
    // na afloop dicht.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpFile = program.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return Err(match GetLastError() {
                ERROR_CANCELLED => Problem::NoPermission,
                code => Problem::failed("setup", std::io::Error::from_raw_os_error(code as i32)),
            });
        }
        if info.hProcess.is_null() {
            return Err(Problem::failed("setup", "Windows did not start it"));
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut exit = 0;
        let known = GetExitCodeProcess(info.hProcess, &mut exit) != 0;
        CloseHandle(info.hProcess);
        if known { Ok(exit) } else { Err(Problem::failed("setup", "Windows did not say how it ended")) }
    }
}
