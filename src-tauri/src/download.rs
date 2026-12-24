//! Een setup downloaden en nakijken voordat er iets van gestart wordt.
//!
//! - Alleen van de releases van de app zelf, volgens de catalogus.
//! - Heeft de app een sleutel, dan moet de handtekening van de maker kloppen. Die
//!   controle loopt mee met het downloaden.
//! - Op Windows moet ook de handtekening van Windows kloppen (`authenticode.rs`).
//!
//! De map is die van de launcher en niet `%TEMP%`: een virusscanner vertrouwt een
//! programma dat daaruit start een stuk minder (openaec-installer#44).

use crate::catalog::App;
use crate::problem::Problem;
use crate::release::{client, File};
use crate::{authenticode, folders, locks, signature};
use reqwest::blocking::{Client, Response};
use reqwest::Url;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Een nagekeken setup. De map verdwijnt als dit verdwijnt.
#[derive(Debug)]
pub struct Download {
    pub file: PathBuf,
    folder: Option<PathBuf>,
}

impl Download {
    /// Laat het bestand staan: de setup van de launcher zelf draait nog als de launcher
    /// al dicht is. `clean` ruimt het bij de volgende start op.
    pub fn keep(mut self) -> PathBuf {
        self.folder = None;
        self.file.clone()
    }

    #[cfg(test)]
    pub fn fake(file: PathBuf) -> Self {
        Self { file, folder: None }
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        if let Some(folder) = &self.folder {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

fn root() -> Result<PathBuf, Problem> {
    folders::state().map(|d| d.join("downloads")).ok_or_else(|| Problem::failed("folder", "there is no folder for downloads"))
}

/// Ruim op wat van een vorige keer bleef liggen. Waar een andere launcher mee bezig is,
/// zoals die op de opdrachtregel, blijft staan.
pub fn clean() {
    let Some(folders) = root().ok().and_then(|root| std::fs::read_dir(root).ok()) else { return };
    for folder in folders.flatten() {
        if let Some(_claim) = locks::take(&folder.file_name().to_string_lossy()) {
            let _ = std::fs::remove_dir_all(folder.path());
        }
    }
}

/// `progress` krijgt hoeveel er binnen is en geeft `false` om te stoppen.
pub fn fetch(app: &App, file: &File, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<Download, Problem> {
    let url = allowed(app, file)?;
    let client = client()?;
    let sign = match (&app.pubkey, &file.signature) {
        (None, _) => None,
        (Some(key), Some(sign)) => Some(signature::Check::new(key, sign)?),
        (Some(key), None) => Some(signature::Check::new(key, &beside(&client, &url)?)?),
    };
    let folder = root()?.join(&app.id);
    let disk = |e: std::io::Error| Problem::failed("download", e);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(disk)?;
    let mut download = Download { file: folder.join(&file.name), folder: Some(folder) };

    let mut answer = get(&client, url)?;
    let total = answer.content_length().or(file.size);
    let mut check = sign.as_ref().map(signature::Check::start).transpose()?;
    let mut out = std::fs::File::create(&download.file).map_err(disk)?;
    let (mut buffer, mut received) = (vec![0; 256 * 1024], 0);
    loop {
        if !progress(received, total) {
            return Err(Problem::Cancelled);
        }
        let read = answer.read(&mut buffer).map_err(|_| Problem::Offline)?;
        if read == 0 {
            break;
        }
        out.write_all(&buffer[..read]).map_err(disk)?;
        if let Some(check) = &mut check {
            check.update(&buffer[..read]);
        }
        received += read as u64;
    }
    drop(out);
    let signed = check.is_some();
    if let Some(mut check) = check {
        check.finalize().map_err(|e| Problem::BadSignature { detail: e.to_string() })?;
    }
    if download.file.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        download.file = unpack(&download.file)?;
    }
    authenticode::check(&download.file, signed || app.allow_unsigned)?;
    Ok(download)
}

/// Het adres, als het van de releases van de app is. Eerst ontleed, zodat hier hetzelfde
/// adres wordt nagekeken als er straks opgehaald wordt.
fn allowed(app: &App, file: &File) -> Result<Url, Problem> {
    let from = format!("https://github.com/{}/releases/", app.repo.as_deref().unwrap_or_default()).to_ascii_lowercase();
    let plain = !file.name.is_empty() && !file.name.contains(['/', '\\', ':']) && file.name != "..";
    Url::parse(&file.url)
        .ok()
        .filter(|url| plain && url.as_str().to_ascii_lowercase().starts_with(&from) && !url.path().to_ascii_lowercase().contains("%2f"))
        .ok_or_else(|| Problem::failed("download", format!("{} is not a release of {}", file.url, app.name)))
}

fn get(client: &Client, url: Url) -> Result<Response, Problem> {
    let answer = client.get(url).send().map_err(|_| Problem::Offline)?;
    match answer.status().as_u16() {
        200 => Ok(answer),
        status => Err(Problem::Github { status }),
    }
}

/// De handtekening staat als `.sig` naast het bestand.
fn beside(client: &Client, url: &Url) -> Result<String, Problem> {
    let mut sign = url.clone();
    sign.set_path(&format!("{}.sig", url.path()));
    match get(client, sign) {
        Ok(answer) => answer.text().map_err(|_| Problem::Offline),
        Err(Problem::Github { status: 404 }) => Err(Problem::NotSigned),
        Err(problem) => Err(problem),
    }
}

/// Haal de setup uit een `.nsis.zip`: precies één programma, zonder mappen.
fn unpack(archive: &Path) -> Result<PathBuf, Problem> {
    let wrong = |e: &dyn std::fmt::Display| Problem::failed("unpack", e);
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive).map_err(|e| wrong(&e))?).map_err(|e| wrong(&e))?;
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok()).map(|n| n.into_owned()).filter(|n| n.to_ascii_lowercase().ends_with(".exe")).collect();
    let [name] = names.as_slice() else { return Err(wrong(&"there has to be one setup in the zip")) };
    if name.contains(['/', '\\', ':']) {
        return Err(wrong(&"the setup in the zip is in a folder"));
    }
    let setup = archive.with_file_name(name);
    let mut entry = zip.by_name(name).map_err(|e| wrong(&e))?;
    std::fs::File::create(&setup).and_then(|mut out| std::io::copy(&mut entry, &mut out)).map_err(|e| wrong(&e))?;
    Ok(setup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release::Format;

    #[test]
    fn only_from_the_releases_of_the_app() {
        let app = App { repo: Some("OpenAEC-Foundation/open-calc-studio".into()), ..App::default() };
        let file = |url: &str, name: &str| File { format: Format::Exe, for_user: false, name: name.into(), url: url.into(), size: None, signature: None };
        let own = "https://github.com/openaec-foundation/open-calc-studio/releases/download/v1/a.exe";
        assert!(allowed(&app, &file(own, "a.exe")).is_ok());
        for (url, name) in [
            ("https://github.com/someone/open-calc-studio/releases/download/v1/a.exe", "a.exe"),
            ("http://github.com/OpenAEC-Foundation/open-calc-studio/releases/download/v1/a.exe", "a.exe"),
            ("https://github.com/OpenAEC-Foundation/open-calc-studio-fake/releases/a.exe", "a.exe"),
            ("https://github.com/OpenAEC-Foundation/open-calc-studio/releases/../../../x/a.exe", "a.exe"),
            ("https://github.com/OpenAEC-Foundation/open-calc-studio/releases/%2e%2e/%2E%2e/%2e./x/a.exe", "a.exe"),
            (r"https://github.com/OpenAEC-Foundation/open-calc-studio/releases/..\..\..\x\a.exe", "a.exe"),
            ("https://github.com@evil.example/OpenAEC-Foundation/open-calc-studio/releases/a.exe", "a.exe"),
            (own, "../a.exe"),
            (own, r"C:\a.exe"),
            (own, ""),
        ] {
            assert!(allowed(&app, &file(url, name)).is_err(), "{url} {name}");
        }
    }

    #[test]
    fn unpacks_exactly_one_setup() {
        let folder = tempfile::tempdir().unwrap();
        let zip = |entries: &[&str]| {
            let path = folder.path().join("x.nsis.zip");
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for name in entries {
                zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(b"MZ").unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let setup = unpack(&zip(&["readme.txt", "Open Planner Studio-setup.exe"])).unwrap();
        assert_eq!((setup.file_name().unwrap().to_str(), std::fs::read(&setup).unwrap()), (Some("Open Planner Studio-setup.exe"), b"MZ".to_vec()));
        for entries in [&["readme.txt"][..], &["a.exe", "b.exe"], &["map/a.exe"], &["../a.exe"]] {
            assert!(unpack(&zip(entries)).is_err(), "{entries:?}");
        }
    }
}
