//! Met wat voor setup een app geïnstalleerd is, en hoe je zo'n setup zonder vragen laat
//! installeren, bijwerken en verwijderen.
//!
//! Een opdracht is altijd een programma met losse argumenten, nooit één regel voor een
//! shell.

use crate::problem::Problem;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Setup {
    /// De setup van Tauri.
    Nsis,
    Inno,
    Msi,
    /// Linux: één bestand in de map van de launcher.
    AppImage,
    /// Niet door de launcher geïnstalleerd, maar bijvoorbeeld met flatpak of het pakketbeheer
    /// van Linux. De launcher kan haar openen; bijwerken en verwijderen gaat daar.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Elsewhere,
    /// Een ander soort setup: die doorloopt de gebruiker zelf.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    /// Voor iedereen op deze computer; daarvoor vraagt Windows toestemming.
    Machine,
}

/// Een programma met zijn argumenten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
}

impl Call {
    fn new(program: impl Into<String>, args: &[&str]) -> Self {
        Self { program: program.into(), args: args.iter().map(ToString::to_string).collect() }
    }
}

impl Setup {
    /// Wat voor setup dit bestand is. Elke soort kent andere argumenten; een setup die ze
    /// niet kent, zou zijn venster openen.
    pub fn of(file: &Path) -> Result<Self, Problem> {
        let extension = file.extension().unwrap_or_default().to_ascii_lowercase();
        match extension.to_str() {
            Some("msi") => Ok(Self::Msi),
            Some("appimage") => Ok(Self::AppImage),
            _ => maker(std::fs::File::open(file).map_err(|e| Problem::failed("setup", e))?).map_err(|e| Problem::failed("setup", e)),
        }
    }

    /// Installeer zonder vragen. `over`: er staat al een versie, voor deze gebruiker of
    /// voor iedereen.
    pub fn install(self, file: &Path, over: Option<Scope>) -> Call {
        let path = file.to_string_lossy();
        match self {
            // `/UPDATE`: instellingen, snelkoppelingen en opstarten met Windows blijven zoals ze zijn.
            Self::Nsis => Call::new(path, if over.is_some() { &["/S", "/UPDATE"] } else { &["/S"] }),
            Self::Inno => {
                let mut call = Call::new(path, &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
                call.args.extend(over.map(|scope| if scope == Scope::User { "/CURRENTUSER" } else { "/ALLUSERS" }.to_string()));
                call
            }
            // `/passive`: alleen een voortgangsbalk van Windows.
            Self::Msi => Call::new(msiexec(), &["/i", &path, "/passive", "/norestart"]),
            Self::AppImage | Self::Elsewhere | Self::Unknown => Call::new(path, &[]),
        }
    }

    /// Verwijder zonder vragen, met de opdracht die in het register staat.
    pub fn uninstall(self, command: &str) -> Call {
        let (program, args) = split_program(command);
        let mut args = split(args);
        let more: &[&str] = match self {
            Self::Msi => {
                // `/I` opent bij een MSI het venster om te wijzigen; `/X` verwijdert.
                for arg in &mut args {
                    if arg.get(..2).is_some_and(|start| start.eq_ignore_ascii_case("/i")) {
                        arg.replace_range(..2, "/X");
                    }
                }
                &["/passive", "/norestart"]
            }
            Self::Inno => &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"],
            Self::Nsis => &["/S"],
            Self::AppImage | Self::Elsewhere | Self::Unknown => &[],
        };
        args.extend(more.iter().map(ToString::to_string));
        Call { program, args }
    }

    /// Wat de exitcode van de setup betekent. `Ok(true)`: klaar, maar Windows moet eerst
    /// opnieuw opstarten.
    pub fn verdict(self, exit: u32) -> Result<bool, Problem> {
        match (self, exit) {
            (_, 0) => Ok(false),
            (Self::Msi, 3010 | 1641) => Ok(true),
            (Self::Msi, 1618) => Err(Problem::OtherSetup),
            // Iemand klikte op Nee, of het beleid van de computer staat het niet toe. Een setup
            // van Inno stelt hier zelf geen vragen, dus daar kan alleen Windows gestopt zijn.
            (Self::Msi, 1602 | 1625) | (Self::Inno, 2 | 5) => Err(Problem::NoPermission),
            (_, exit) => Err(Problem::SetupFailed { exit }),
        }
    }

    /// Ook zo, voor het verwijderen. Na een Nee geven een MSI en Inno dezelfde code als na
    /// een fout, dus dan is niet te zeggen welke van de twee het was.
    pub fn removed(self, exit: u32) -> Result<(), Problem> {
        match self.verdict(exit) {
            Err(Problem::SetupFailed { exit }) => Err(Problem::NotRemoved { exit }),
            other => other.map(drop),
        }
    }
}

/// Elke maker laat zijn naam achter in de setup.
fn maker(mut file: impl std::io::Read) -> std::io::Result<Setup> {
    const NAMES: [(&[u8], Setup); 2] = [(b"NullsoftInst", Setup::Nsis), (b"Inno Setup Setup Data", Setup::Inno)];
    // Een naam kan op de grens van twee stukken staan.
    const OVERLAP: usize = 32;
    let mut buffer = vec![0; 1 << 20];
    let mut kept = 0;
    loop {
        let read = file.read(&mut buffer[kept..])?;
        if read == 0 {
            return Ok(Setup::Unknown);
        }
        let filled = kept + read;
        for (name, setup) in NAMES {
            if buffer[..filled].windows(name.len()).any(|w| w == name) {
                return Ok(setup);
            }
        }
        kept = filled.min(OVERLAP);
        buffer.copy_within(filled - kept..filled, 0);
    }
}

fn msiexec() -> String {
    std::env::var("SYSTEMROOT").map_or_else(|_| "msiexec.exe".into(), |root| format!(r"{root}\System32\msiexec.exe"))
}

/// Het programma vooraan een opdracht uit het register, en de rest.
pub fn split_program(command: &str) -> (String, &str) {
    let command = command.trim();
    if let Some((program, rest)) = command.strip_prefix('"').and_then(|c| c.split_once('"')) {
        return (program.into(), rest);
    }
    // Zonder aanhalingstekens kan er een spatie in het pad staan.
    let end = command.to_ascii_lowercase().find(".exe").map_or_else(|| command.find(' ').unwrap_or(command.len()), |at| at + 4);
    (command[..end].into(), &command[end..])
}

/// Argumenten zoals Windows ze leest: aanhalingstekens houden bij elkaar.
fn split(text: &str) -> Vec<String> {
    let (mut out, mut current, mut quoted) = (Vec::new(), String::new(), false);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => out.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    out.push(current);
    out.retain(|arg| !arg.is_empty());
    out
}

/// Argumenten als één regel, voor het venster van Windows dat om toestemming vraagt.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn join(args: &[String]) -> String {
    let quote = |arg: &String| if arg.is_empty() || arg.contains([' ', '\t', '"']) { format!("\"{}\"", arg.replace('"', "\\\"")) } else { arg.clone() };
    args.iter().map(quote).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_installs_without_questions() {
        let args = |setup: Setup, over| setup.install(Path::new("C:/My Setup.exe"), over).args;
        assert_eq!(args(Setup::Nsis, None), ["/S"]);
        assert_eq!(args(Setup::Nsis, Some(Scope::User)), ["/S", "/UPDATE"]);
        assert_eq!(args(Setup::Inno, Some(Scope::User)).last().unwrap(), "/CURRENTUSER");
        assert_eq!(args(Setup::Inno, Some(Scope::Machine)).last().unwrap(), "/ALLUSERS");
        let msi = Setup::Msi.install(Path::new("C:/My Setup.msi"), None);
        assert!(msi.program.ends_with("msiexec.exe"));
        assert_eq!(msi.args, ["/i", "C:/My Setup.msi", "/passive", "/norestart"]);
    }

    #[test]
    fn uninstalls_with_the_command_of_the_registry() {
        let call = Setup::Msi.uninstall("MsiExec.exe /I{B839249A-32F4}");
        assert_eq!((call.program.as_str(), call.args), ("MsiExec.exe", vec!["/X{B839249A-32F4}".to_string(), "/passive".into(), "/norestart".into()]));
        let call = Setup::Nsis.uninstall(r#""C:\a b\uninstall.exe" /x "c d""#);
        assert_eq!((call.program.as_str(), call.args), (r"C:\a b\uninstall.exe", vec!["/x".to_string(), "c d".into(), "/S".into()]));
        assert_eq!(Setup::Inno.uninstall(r"C:\a b\unins000.exe").program, r"C:\a b\unins000.exe");
    }

    #[test]
    fn exit_codes_say_what_happened() {
        assert_eq!(Setup::Nsis.verdict(0), Ok(false));
        assert_eq!(Setup::Msi.verdict(3010), Ok(true));
        assert_eq!(Setup::Msi.verdict(1618), Err(Problem::OtherSetup));
        assert_eq!(Setup::Nsis.verdict(1), Err(Problem::SetupFailed { exit: 1 }));
        assert_eq!(Setup::Inno.verdict(2), Err(Problem::NoPermission));
        assert_eq!((Setup::Msi.removed(0), Setup::Msi.removed(1602)), (Ok(()), Err(Problem::NoPermission)));
        assert_eq!(Setup::Msi.removed(1603), Err(Problem::NotRemoved { exit: 1603 }));
        assert_eq!(Setup::Msi.verdict(1603), Err(Problem::SetupFailed { exit: 1603 }));
    }

    #[test]
    fn sees_who_made_a_setup() {
        // De naam precies op de grens van twee stukken.
        let mut data = vec![7u8; (1 << 20) - 5];
        data.extend(b"NullsoftInst rest");
        assert_eq!(maker(&data[..]).unwrap(), Setup::Nsis);
        assert_eq!(maker(&b"xx Inno Setup Setup Data (6.2.0)"[..]).unwrap(), Setup::Inno);
        assert_eq!(maker(&vec![7u8; 3 << 20][..]).unwrap(), Setup::Unknown);
    }

    #[test]
    fn joins_what_windows_splits_again() {
        assert_eq!(join(&["/i".into(), r"C:\My Setup.msi".into(), "/passive".into()]), r#"/i "C:\My Setup.msi" /passive"#);
    }
}
