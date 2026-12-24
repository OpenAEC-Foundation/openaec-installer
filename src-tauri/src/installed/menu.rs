//! Het menu van Linux: elke geïnstalleerde app zet daar een `.desktop`-bestand neer, of ze
//! nu uit het pakketbeheer, flatpak of snap komt, of zichzelf erin zette. Zo ziet de
//! launcher ook apps die hij niet zelf installeerde.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub file: PathBuf,
    pub name: String,
    /// Het programma dat dit start, als dat er staat.
    pub program: Option<PathBuf>,
}

/// De datamappen waar apps een menu-item neerzetten; die van de gebruiker staat vooraan.
pub fn places(data: &Path) -> Vec<PathBuf> {
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    // Flatpak en snap staan niet bij elk bureaublad in XDG_DATA_DIRS.
    let known = [data.to_path_buf(), data.join("flatpak/exports/share"), "/var/lib/flatpak/exports/share".into(), "/var/lib/snapd/desktop".into()];
    let mut places: Vec<PathBuf> = Vec::new();
    for place in known.into_iter().chain(system.split(':').map(PathBuf::from)) {
        if place.is_absolute() && !places.contains(&place) {
            places.push(place);
        }
    }
    places
}

pub fn entries(places: &[PathBuf]) -> Vec<Entry> {
    let files = places.iter().flat_map(|place| std::fs::read_dir(place.join("applications")).into_iter().flatten().flatten()).map(|e| e.path());
    files.filter(|f| f.extension().is_some_and(|e| e == "desktop")).filter_map(|f| read(&f, &std::fs::read_to_string(&f).ok()?)).collect()
}

fn read(file: &Path, text: &str) -> Option<Entry> {
    // Na het eerste blok staan alleen nog acties, zoals Nieuw venster.
    let lines = text.lines().skip_while(|l| l.trim() != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['));
    let (mut name, mut exec, mut hidden) = (None, None, false);
    for (key, value) in lines.filter_map(|l| l.split_once('=')) {
        match key.trim() {
            "Name" => name = Some(value.trim().to_string()),
            "Exec" => exec = Some(value.trim()),
            "Hidden" => hidden = value.trim() == "true",
            _ => {}
        }
    }
    let program = exec.and_then(|exec| program(file, &words(exec)));
    name.filter(|_| !hidden).map(|name| Entry { file: file.into(), name, program })
}

fn program(entry: &Path, words: &[String]) -> Option<PathBuf> {
    // `env NAAM=waarde programma`, zoals snap doet.
    let mut words = words.iter().map(String::as_str);
    let mut first = words.next()?;
    if Path::new(first).file_name()? == "env" {
        first = words.find(|word| !word.contains('='))?;
    }
    if Path::new(first).file_name()? == "flatpak" {
        // Flatpak zet voor elke app een eigen programma neer, naast `share`.
        let own = entry.parent()?.parent()?.with_file_name("bin").join(entry.file_stem()?);
        return own.is_file().then_some(own);
    }
    let found = if first.contains('/') { Some(PathBuf::from(first)) } else { std::env::split_paths(&std::env::var_os("PATH")?).map(|folder| folder.join(first)).find(|p| p.is_file()) };
    found.filter(|p| p.is_absolute() && p.is_file())
}

/// De woorden van `Exec`. Een backslash telt twee keer: eerst in het bestand zelf, en dan
/// binnen de aanhalingstekens.
fn words(exec: &str) -> Vec<String> {
    let exec = exec.replace("\\\\", "\\");
    let (mut words, mut word, mut quoted, mut chars) = (Vec::new(), String::new(), false, exec.chars());
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => word.extend(chars.next()),
            '%' => word.extend(chars.next().filter(|c| *c == '%')),
            c if c.is_whitespace() && !quoted => words.push(std::mem::take(&mut word)),
            c => word.push(c),
        }
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_words_of_a_command() {
        assert_eq!(words(r#""/a b/App \\"x\\" 100%%.AppImage" --new %U"#), [r#"/a b/App "x" 100%.AppImage"#, "--new"]);
        assert_eq!(words("open-speech-studio"), ["open-speech-studio"]);
    }

    #[test]
    fn finds_the_program_behind_an_entry() {
        let folder = tempfile::tempdir().unwrap();
        let place = |path: &str, text: &str| {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        };
        let app = place("a b/App.AppImage", "x");
        let flatpak = place("flatpak/exports/bin/io.x.Cad", "x");
        place("applications/app.desktop", &format!("[Desktop Entry]\nName=App\nName[nl]=Iets\nExec=\"{}\" %U\n[Desktop Action new]\nName=New\nExec=/nope\n", app.display()));
        place("applications/env.desktop", &format!("[Desktop Entry]\nName=Env\nExec=env A=b \"{}\"\n", app.display()));
        place("applications/gone.desktop", "[Desktop Entry]\nName=Gone\nExec=/nope/app\n");
        place("applications/hidden.desktop", "[Desktop Entry]\nName=Hidden\nExec=/bin/sh\nHidden=true\n");
        place("flatpak/exports/share/applications/io.x.Cad.desktop", "[Desktop Entry]\nName=Cad\nExec=/usr/bin/flatpak run --branch=stable io.x.Cad @@u %U @@\n");

        let found = entries(&[folder.path().into(), folder.path().join("flatpak/exports/share")]);
        let program = |name: &str| found.iter().find(|e| e.name == name).map(|e| e.program.clone());
        assert_eq!(program("App"), Some(Some(app.clone())));
        assert_eq!(program("Env"), Some(Some(app)));
        assert_eq!(program("Cad"), Some(Some(flatpak)));
        assert_eq!(program("Gone"), Some(None));
        assert_eq!(program("Hidden"), None);
    }
}
