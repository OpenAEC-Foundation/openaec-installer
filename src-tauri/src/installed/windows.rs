//! Windows houdt in het register bij wat er geïnstalleerd is, per gebruiker en voor
//! iedereen.

use super::{Installation, Installed};
use crate::catalog::{self, App};
use crate::setup::{split_program, Scope, Setup};
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

pub fn scan() -> Installed {
    let places = [
        (HKEY_CURRENT_USER, Scope::User, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, Scope::Machine, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, Scope::Machine, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];
    let mut found = Installed::new();
    for (hive, scope, path) in places {
        let Ok(list) = RegKey::predef(hive).open_subkey(path) else { continue };
        for key in list.enum_keys().flatten() {
            if let Some((app, installation)) = list.open_subkey(&key).ok().and_then(|entry| read(&key, &entry, scope)) {
                found.entry(app.id.clone()).or_default().push(installation);
            }
        }
    }
    found
}

fn read(key: &str, entry: &RegKey, scope: Scope) -> Option<(&'static App, Installation)> {
    let text = |name: &str| entry.get_value::<String, _>(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let inno = key.to_ascii_lowercase().ends_with("_is1") || text("Inno Setup: App Path").is_some();
    let name = text("DisplayName").map(|name| if inno { without_mark(&name).into() } else { name })?;
    let old = |app: &App| app.old_names.iter().any(|n| n.eq_ignore_ascii_case(&name));
    let app = catalog::apps().find(|app| app.in_registry().eq_ignore_ascii_case(&name) || old(app))?;
    let uninstall = text("UninstallString");
    let installation = Installation {
        version: text("DisplayVersion"),
        program: program(app, text("DisplayIcon"), text("InstallLocation"), uninstall.as_deref()),
        scope,
        setup: setup(entry.get_value::<u32, _>("WindowsInstaller").is_ok_and(|msi| msi == 1), uninstall.as_deref(), inno),
        old_name: old(app).then_some(name),
        uninstall,
    };
    Some((app, installation))
}

/// Staat een app er voor één gebruiker en voor iedereen op, dan zet Inno dat achter de naam
/// van de tweede, in de taal van de setup: `App (Current user)`.
fn without_mark(name: &str) -> &str {
    name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map_or(name, |(name, _)| name)
}

fn setup(msi: bool, uninstall: Option<&str>, inno: bool) -> Setup {
    if msi || uninstall.is_some_and(|u| u.to_ascii_lowercase().contains("msiexec")) {
        Setup::Msi
    } else if inno {
        Setup::Inno
    } else {
        Setup::Nsis
    }
}

/// Waar het programma staat. Niet elke setup schrijft dat op.
fn program(app: &App, icon: Option<String>, folder: Option<String>, uninstall: Option<&str>) -> Option<PathBuf> {
    if let Some(program) = icon.as_deref().map(from_icon).filter(|p| is_program(p) && p.is_file()) {
        return Some(program);
    }
    let name = app.exe_name.as_deref()?;
    let names = [Some(name), app.old_exe_name.as_deref()];
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    // De uninstaller van NSIS en Inno staat naast de app.
    let beside = uninstall.map(|u| PathBuf::from(split_program(u).0)).filter(|p| p.is_absolute()).and_then(|p| Some(p.parent()?.to_path_buf()));
    let usual = [var("LOCALAPPDATA"), var("LOCALAPPDATA").map(|d| d.join("Programs")), var("ProgramFiles"), var("ProgramFiles(x86)")];
    let usual = usual.into_iter().flatten().flat_map(|root| [root.join(app.in_registry()), root.join(name.trim_end_matches(".exe"))]);
    let mut folders = folder.map(|f| PathBuf::from(f.trim_matches('"'))).into_iter().chain(beside).chain(usual);
    folders.find_map(|folder| names.iter().flatten().map(|name| folder.join(name)).find(|p| p.is_file()))
}

/// `"C:\...\app.exe",0`: het pad, soms met het nummer van het plaatje erachter.
fn from_icon(icon: &str) -> PathBuf {
    let path = icon.rsplit_once(',').filter(|(_, n)| n.trim().parse::<i32>().is_ok()).map_or(icon, |(path, _)| path);
    PathBuf::from(path.trim().trim_matches('"'))
}

fn is_program(path: &Path) -> bool {
    let uninstaller = path.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().starts_with("unins"));
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && !uninstaller
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_what_kind_of_setup_it_was() {
        assert_eq!(setup(true, Some("MsiExec.exe /I{B839249A}"), false), Setup::Msi);
        assert_eq!(setup(false, Some("MsiExec.exe /X{B839249A}"), false), Setup::Msi);
        assert_eq!(setup(false, Some(r#""C:\a b\unins000.exe""#), true), Setup::Inno);
        assert_eq!(setup(false, Some(r#""C:\a b\uninstall.exe""#), false), Setup::Nsis);
    }

    #[test]
    fn knows_the_second_copy_of_inno() {
        assert_eq!(["App (Current user)", "App (Alle gebruikers)", "App"].map(without_mark), ["App"; 3]);
    }

    #[test]
    fn finds_the_program_next_to_its_uninstaller() {
        let folder = tempfile::Builder::new().prefix("a b").tempdir().unwrap();
        let exe = folder.path().join("tool.exe");
        std::fs::write(&exe, b"x").unwrap();
        std::fs::write(folder.path().join("uninstall.exe"), b"x").unwrap();
        let app = App { name: "Geen Echte App".into(), exe_name: Some("tool.exe".into()), ..App::default() };
        let uninstall = format!("\"{}\" /x", folder.path().join("uninstall.exe").display());
        assert_eq!(program(&app, None, None, Some(&uninstall)), Some(exe.clone()));
        assert_eq!(program(&app, None, Some(format!("\"{}\"", folder.path().display())), None), Some(exe.clone()));
        assert_eq!(program(&app, Some(format!("\"{}\",0", exe.display())), None, None), Some(exe));
        assert_eq!(program(&app, None, None, Some("MsiExec.exe /X{B839249A}")), None);
        // Een installatie van vóór de nieuwe naam van het programma.
        let app = App { exe_name: Some("new.exe".into()), old_exe_name: Some("tool.exe".into()), ..app };
        assert_eq!(program(&app, None, None, Some(&uninstall)), Some(folder.path().join("tool.exe")));
        std::fs::write(folder.path().join("new.exe"), b"x").unwrap();
        assert_eq!(program(&app, None, None, Some(&uninstall)), Some(folder.path().join("new.exe")));
    }
}
