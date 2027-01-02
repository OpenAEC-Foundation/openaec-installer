//! De nieuwste release van een app, en welke setup erin bij deze computer past.
//!
//! Drie bronnen, in deze volgorde:
//!
//! 1. `latest.json` van de release zelf, voor een app met een sleutel in de catalogus:
//!    daar staat bij elk bestand een handtekening.
//! 2. Het releasebestand (`FEED_URL`): één bestand met de laatste release van elke app,
//!    dat een workflow van deze repository elk kwartier maakt (`scripts/build-feed.mjs`).
//! 3. De GitHub API, alleen als dat bestand ontbreekt, te oud is of de app niet kent. Die
//!    geeft zonder account 60 antwoorden per uur per netwerk.
//!
//! De markering "latest" van GitHub kan achterlopen op de nieuwste release
//! (open-planner-studio#1021). `latest.json` volgt die markering, dus een nieuwere
//! release in het releasebestand wint ervan.

use crate::catalog::App;
use crate::problem::Problem;
use crate::setup::{Scope, Setup};
use crate::version;
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const AGENT: &str = "OpenAEC-Installer (https://github.com/OpenAEC-Foundation)";
/// Voor een test te vervangen met `OPENAEC_RELEASE_FEED`.
const FEED_URL: &str = "https://openaec-foundation.github.io/openaec-installer/releases.json";
/// Een ouder releasebestand telt niet: dan werkt de workflow niet meer.
const FEED_AGE: u64 = 6 * 60 * 60;
/// Zo lang mag GitHub stil zijn. Dit geldt per stuk dat binnenkomt, dus een grote
/// download mag zo lang duren als nodig.
const SILENCE: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub page_url: Option<String>,
    pub published_at: Option<String>,
    /// De setups voor dit systeem; de beste voor een nieuwe installatie staat vooraan.
    pub files: Vec<File>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub format: Format,
    /// Een setup die alleen voor de huidige gebruiker installeert, naast een gewone.
    pub for_user: bool,
    pub name: String,
    pub url: String,
    pub size: Option<u64>,
    /// De handtekening van de maker, als de bron die geeft.
    pub signature: Option<String>,
}

/// Aan de naam is te zien wat voor bestand het is. Met welk programma een `.exe` is
/// gemaakt, staat erin (`Setup::of`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Exe,
    Msi,
    AppImage,
}

impl Release {
    /// Het bestand om een installatie van deze soort mee bij te werken. Een andere soort
    /// zou de app er een tweede keer naast zetten.
    pub fn matching(&self, setup: Setup, scope: Scope) -> Option<&File> {
        let find = |format, for_user| self.files.iter().find(|f| f.format == format && f.for_user == for_user);
        match setup {
            Setup::Msi => find(Format::Msi, false),
            Setup::AppImage => find(Format::AppImage, false),
            Setup::Nsis | Setup::Inno if scope == Scope::User => find(Format::Exe, true).or_else(|| find(Format::Exe, false)),
            Setup::Nsis | Setup::Inno => find(Format::Exe, false),
            Setup::Elsewhere | Setup::Unknown => None,
        }
    }
}

pub fn client() -> Result<Client, Problem> {
    client_with(SILENCE)
}

fn client_with(silence: Duration) -> Result<Client, Problem> {
    // De tijd van een `blocking::Client` geldt per handeling, niet voor de hele download.
    Client::builder().user_agent(AGENT).connect_timeout(silence).timeout(silence).build().map_err(|e| Problem::failed("connection", e))
}

/// De nieuwste release van elke app, tegelijk opgehaald.
pub fn fetch<'a>(apps: impl Iterator<Item = &'a App>) -> BTreeMap<String, Result<Release, Problem>> {
    let apps: Vec<&App> = apps.collect();
    let client = match client() {
        Ok(client) => client,
        Err(problem) => return apps.into_iter().map(|a| (a.id.clone(), Err(problem.clone()))).collect(),
    };
    // Tegelijk: is er geen internet, dan is dat na één keer wachten duidelijk.
    let (feed, manifests) = std::thread::scope(|scope| {
        let feed = scope.spawn(|| Feed::fetch(&client));
        let manifests = each(&apps, |app| Manifest::fetch(&client, app));
        (feed.join().unwrap_or(Err(Problem::Offline)), manifests)
    });
    let manifests: BTreeMap<&str, Option<Manifest>> = apps.iter().map(|a| a.id.as_str()).zip(manifests.into_iter().map(Option::flatten)).collect();
    let releases = each(&apps, |app| of(&client, app, manifests[app.id.as_str()].as_ref(), &feed));
    apps.iter().map(|a| a.id.clone()).zip(releases.into_iter().map(|r| r.unwrap_or(Err(Problem::Offline)))).collect()
}

/// Doe iets voor elke app tegelijk; `None` als het vastliep.
fn each<T: Send>(apps: &[&App], act: impl Fn(&App) -> T + Sync) -> Vec<Option<T>> {
    std::thread::scope(|scope| {
        let act = &act;
        let running: Vec<_> = apps.iter().map(|app| scope.spawn(move || act(app))).collect();
        running.into_iter().map(|thread| thread.join().ok()).collect()
    })
}

fn of(client: &Client, app: &App, manifest: Option<&Manifest>, feed: &Result<Feed, Problem>) -> Result<Release, Problem> {
    let repo = app.repo.as_deref().ok_or(Problem::NoReleases)?;
    let listed = feed.as_ref().ok().and_then(|f| f.releases.get(&repo.to_ascii_lowercase()));
    let newer = |manifest: &Manifest| listed.is_some_and(|r| r["published_at"].as_str().zip(manifest.pub_date.as_deref()).is_some_and(|(feed, manifest)| feed > manifest));
    if let Some(release) = manifest.filter(|m| !newer(m)).and_then(|m| m.release(repo, listed)) {
        return Ok(release);
    }
    match listed {
        Some(Value::Null) => Err(Problem::NoReleases),
        Some(release) => from_github(app, release),
        None => from_github(app, newest(&ask_api(client, repo)?).ok_or(Problem::NoReleases)?),
    }
}

#[derive(Debug, Deserialize)]
struct Feed {
    /// Seconden sinds 1970.
    generated_unix: u64,
    /// Per repository (kleine letters) de laatste release zoals de API haar geeft, of
    /// `null` zonder release.
    releases: HashMap<String, Value>,
}

impl Feed {
    fn fetch(client: &Client) -> Result<Self, Problem> {
        let url = std::env::var("OPENAEC_RELEASE_FEED").unwrap_or_else(|_| FEED_URL.into());
        let feed: Self = client.get(url).send().and_then(Response::error_for_status).and_then(Response::json).map_err(|_| Problem::Offline)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        if feed.fresh(now) { Ok(feed) } else { Err(Problem::Offline) }
    }

    fn fresh(&self, now: u64) -> bool {
        now.saturating_sub(self.generated_unix) <= FEED_AGE
    }
}

/// `latest.json`, zoals de updater van Tauri het maakt en leest.
#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    pub_date: Option<String>,
    platforms: BTreeMap<String, Signed>,
}

#[derive(Debug, Deserialize)]
struct Signed {
    signature: String,
    url: String,
}

impl Manifest {
    /// Alleen voor een app met een sleutel; zonder is de handtekening niet na te kijken.
    fn fetch(client: &Client, app: &App) -> Option<Self> {
        let repo = app.repo.as_deref().filter(|_| app.pubkey.is_some())?;
        client.get(format!("https://github.com/{repo}/releases/latest/download/latest.json")).send().ok()?.error_for_status().ok()?.json().ok()
    }

    /// `None` als er niets in staat voor dit systeem.
    fn release(&self, repo: &str, listed: Option<&Value>) -> Option<Release> {
        let system = if cfg!(windows) { "windows-x86_64" } else { "linux-x86_64" };
        let size = |name: &str| listed?["assets"].as_array()?.iter().find(|a| a["name"] == name)?["size"].as_u64();
        let files = best(self.platforms.iter().filter(|(key, _)| key.starts_with(system)).filter_map(|(_, signed)| {
            let name = file_name(&signed.url);
            rate(name).map(|rated| (rated, File { format: rated.format, for_user: rated.for_user, name: name.into(), url: signed.url.clone(), size: size(name), signature: Some(signed.signature.clone()) }))
        }));
        (!files.is_empty()).then(|| Release {
            version: self.version.trim_start_matches('v').into(),
            page_url: Some(format!("https://github.com/{repo}/releases/latest")),
            published_at: self.pub_date.clone(),
            files,
        })
    }
}

fn ask_api(client: &Client, repo: &str) -> Result<Value, Problem> {
    let answer = client.get(format!("https://api.github.com/repos/{repo}/releases?per_page=10")).send().map_err(|_| Problem::Offline)?;
    match answer.status().as_u16() {
        200 => answer.json().map_err(|_| Problem::Offline),
        404 => Err(Problem::NoReleases),
        403 | 429 => Err(Problem::RateLimited { until: answer.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()?.parse().ok()) }),
        status => Err(Problem::Github { status }),
    }
}

/// De nieuwste gepubliceerde release: geen concept of proefversie, op datum.
fn newest(list: &Value) -> Option<&Value> {
    let published = |r: &&Value| r["draft"] != true && r["prerelease"] != true;
    list.as_array()?.iter().filter(published).max_by_key(|r| r["published_at"].as_str().unwrap_or_default())
}

/// Een release in de vorm van de API.
fn from_github(app: &App, release: &Value) -> Result<Release, Problem> {
    let assets = release["assets"].as_array().map(Vec::as_slice).unwrap_or_default();
    let starting = |prefix: &str| {
        let prefix = prefix.to_ascii_lowercase();
        best(assets.iter().filter_map(|asset| {
            let name = asset["name"].as_str().filter(|n| n.to_ascii_lowercase().starts_with(&prefix))?;
            let rated = rate(name)?;
            Some((rated, File { format: rated.format, for_user: rated.for_user, name: name.into(), url: asset["browser_download_url"].as_str()?.into(), size: asset["size"].as_u64(), signature: None }))
        }))
    };
    let mut files = starting(app.asset_prefix.as_deref().unwrap_or_default());
    // Een release van vóór de nieuwe naam.
    if let Some(old) = app.old_asset_prefix.as_deref().filter(|_| files.is_empty()) {
        files = starting(old);
    }
    // Bij sommige apps wijkt de tag af van de versie van het bestand zelf.
    let version = files.first().and_then(|f| version::in_name(&f.name)).or_else(|| Some(release["tag_name"].as_str()?.trim_start_matches('v')));
    Ok(Release {
        version: version.ok_or(Problem::NoReleases)?.into(),
        page_url: release["html_url"].as_str().map(Into::into),
        published_at: release["published_at"].as_str().map(Into::into),
        files,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rated {
    format: Format,
    for_user: bool,
    /// Hoger is beter voor een nieuwe installatie.
    score: u32,
}

/// Per soort het beste bestand, de beste soort vooraan.
fn best(files: impl Iterator<Item = (Rated, File)>) -> Vec<File> {
    let mut files: Vec<_> = files.collect();
    files.sort_by_key(|(rated, _)| std::cmp::Reverse(rated.score));
    let mut kept: Vec<File> = Vec::new();
    for (_, file) in files {
        if !kept.iter().any(|k| k.format == file.format && k.for_user == file.for_user) {
            kept.push(file);
        }
    }
    kept
}

fn rate(name: &str) -> Option<Rated> {
    if cfg!(windows) {
        rate_windows(name)
    } else if cfg!(target_os = "linux") {
        rate_linux(name)
    } else {
        // Op de Mac installeert de launcher nog niets.
        None
    }
}

fn is_x64(name: &str) -> bool {
    ["x64", "x86_64", "amd64"].iter().any(|a| name.contains(a))
}

fn is_arm(name: &str) -> bool {
    ["arm64", "aarch64", "armv7", "armhf"].iter().any(|a| name.contains(a))
}

/// De setup voor één gebruiker gaat voor: die vraagt geen beheerdersrechten.
fn rate_windows(name: &str) -> Option<Rated> {
    let name = name.to_ascii_lowercase();
    if !cfg!(target_arch = "aarch64") && is_arm(&name) {
        return None;
    }
    let x64 = if is_x64(&name) { 10 } else { 0 };
    let exe = name.ends_with("-setup.exe") || name.ends_with("_setup.exe");
    // Het oudere updateformaat van Tauri: de setup in een zip.
    let zipped = name.ends_with("-setup.nsis.zip");
    if exe || zipped {
        let for_user = name.contains("user-setup");
        return Some(Rated { format: Format::Exe, for_user, score: 80 + x64 + if for_user { 20 } else { 0 } - u32::from(zipped) });
    }
    name.ends_with(".msi").then_some(Rated { format: Format::Msi, for_user: false, score: 50 + x64 })
}

/// Alleen AppImages: die zet de launcher neer zonder beheerdersrechten.
fn rate_linux(name: &str) -> Option<Rated> {
    let name = name.to_ascii_lowercase();
    if !name.ends_with(".appimage") || is_arm(&name) || name.contains("i386") || name.contains("i686") {
        return None;
    }
    Some(Rated { format: Format::AppImage, for_user: false, score: if is_x64(&name) { 100 } else { 90 } })
}

fn file_name(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asset(name: &str) -> Value {
        json!({ "name": name, "browser_download_url": format!("https://github.com/a/b/releases/download/v1/{name}"), "size": 5 })
    }

    fn app(prefix: Option<&str>) -> App {
        App { id: "x".into(), asset_prefix: prefix.map(Into::into), ..App::default() }
    }

    fn names(rate: fn(&str) -> Option<Rated>, names: &[&str]) -> Vec<String> {
        let file = |n: &str, r: Rated| File { format: r.format, for_user: r.for_user, name: n.into(), url: String::new(), size: None, signature: None };
        best(names.iter().filter_map(|n| rate(n).map(|r| (r, file(n, r))))).into_iter().map(|f| f.name).collect()
    }

    /// Een server die de verbinding aanneemt en dan niets zegt, hield een controle
    /// voor altijd vast.
    #[test]
    fn a_silent_server_does_not_hold_the_check() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let start = std::time::Instant::now();
        assert!(client_with(Duration::from_millis(200)).unwrap().get(format!("http://{}/", server.local_addr().unwrap())).send().is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn windows_takes_the_setup_without_admin_rights_first() {
        let all = [
            "App_1.0.0_x64_en-US.msi", "App_1.0.0_x86_en-US.msi", "App_1.0.0_x64-setup.exe", "App_1.0.0_x64-setup.exe.sig", "App_1.0.0_x64-setup.nsis.zip",
            "App_1.0.0_x64_user-setup.exe", "App_1.0.0_amd64.AppImage", "latest.json",
        ];
        assert_eq!(names(rate_windows, &all), ["App_1.0.0_x64_user-setup.exe", "App_1.0.0_x64-setup.exe", "App_1.0.0_x64_en-US.msi"]);
        // Zoals Open CAD Studio: twee architecturen, en een los programma dat geen setup is.
        let cad = ["Cad-v2026.44-windows-arm64-installer.msi", "Cad-v2026.44-windows-x86_64-installer.msi", "Cad-v2026.44-windows-x86_64-portable.exe"];
        if !cfg!(target_arch = "aarch64") {
            assert_eq!(names(rate_windows, &cad), ["Cad-v2026.44-windows-x86_64-installer.msi"]);
        }
    }

    #[test]
    fn linux_takes_only_an_appimage_for_this_processor() {
        let all = ["App_1.0.0_amd64.deb", "App_1.0.0_aarch64.AppImage", "App_1.0.0_i386.AppImage", "App_1.0.0_amd64.AppImage.tar.gz", "App_1.0.0_amd64.AppImage", "App_1.0.0_amd64.AppImage.sig"];
        assert_eq!(names(rate_linux, &all), ["App_1.0.0_amd64.AppImage"]);
    }

    #[test]
    fn an_update_uses_the_same_kind_of_setup() {
        let file = |format, for_user, name: &str| File { format, for_user, name: name.into(), url: String::new(), size: None, signature: None };
        let release = Release { version: "1".into(), page_url: None, published_at: None, files: vec![file(Format::Exe, true, "user"), file(Format::Exe, false, "all"), file(Format::Msi, false, "msi")] };
        let name = |setup, scope| release.matching(setup, scope).map(|f| f.name.as_str());
        assert_eq!(name(Setup::Nsis, Scope::User), Some("user"));
        assert_eq!(name(Setup::Nsis, Scope::Machine), Some("all"));
        assert_eq!(name(Setup::Inno, Scope::User), Some("user"));
        assert_eq!(name(Setup::Msi, Scope::Machine), Some("msi"));
        assert_eq!(name(Setup::AppImage, Scope::User), None);
        let one = Release { files: vec![file(Format::Exe, false, "all")], ..release };
        assert_eq!(one.matching(Setup::Nsis, Scope::User).unwrap().name, "all");
    }

    #[test]
    fn one_app_from_a_release_with_several() {
        let assets = ["Open.Database_2.0.0_x64-setup.exe", "Open.Office_2.0.0_x64-setup.exe", "Open.Database_2.0.0_amd64.AppImage", "Open.Office_2.0.0_amd64.AppImage"].map(asset);
        let release = json!({ "tag_name": "v1", "assets": assets });
        let found = from_github(&app(Some("open.office_")), &release).unwrap();
        assert!(found.files.iter().all(|f| f.name.starts_with("Open.Office_")));
        // De versie komt van het bestand, niet van de tag.
        assert_eq!(found.version, if cfg!(target_os = "macos") { "1" } else { "2.0.0" });
    }

    /// Elke release van Open BIM Suite heeft ook de setups van haar losse producten.
    #[test]
    fn the_suite_by_its_old_and_its_new_name() {
        let suite = crate::catalog::app("open-bim-suite").unwrap();
        let file = |start: &str| if cfg!(windows) { format!("{start}_2026.53.5_x64-setup.exe") } else { format!("{start}_2026.53.5_amd64.AppImage") };
        let others = ["open-3d-viewer-app", "open-bim-viewer", "open-bim-modeller", "open-bim-validator", "open-bim-platform"];
        let found = |starts: &[&str]| {
            let assets: Vec<Value> = others.iter().chain(starts).map(|start| asset(&file(start))).collect();
            from_github(suite, &json!({ "tag_name": "v2026.53.5", "assets": assets })).unwrap().files.into_iter().map(|f| f.name).collect::<Vec<_>>()
        };
        assert!(found(&[]).is_empty());
        if !cfg!(target_os = "macos") {
            assert_eq!(found(&["open-3d-viewer"]), [file("open-3d-viewer")]);
            assert_eq!(found(&["open-bim-suite"]), [file("open-bim-suite")]);
            assert_eq!(found(&["open-3d-viewer", "open-bim-suite"]), [file("open-bim-suite")]);
        }
    }

    #[test]
    fn the_newest_published_release_counts() {
        let list = json!([
            { "tag_name": "old", "published_at": "2026-10-31T11:41:03Z" },
            { "tag_name": "new", "published_at": "2026-11-23T08:41:23Z" },
            { "tag_name": "trial", "prerelease": true, "published_at": "2026-11-28T09:00:00Z" },
            { "tag_name": "draft", "draft": true, "published_at": "2026-11-29T09:00:00Z" }
        ]);
        assert_eq!(newest(&list).unwrap()["tag_name"], "new");
        assert!(newest(&json!([])).is_none() && newest(&json!({})).is_none());
    }

    #[test]
    fn an_old_feed_does_not_count() {
        let feed = Feed { generated_unix: 1000, releases: HashMap::new() };
        assert!(feed.fresh(1000 + FEED_AGE) && !feed.fresh(1001 + FEED_AGE));
    }

    #[test]
    fn reads_latest_json() {
        // Naar open-planner-studio v2026.43.0, met ingekorte handtekeningen.
        let manifest: Manifest = serde_json::from_value(json!({ "version": "v2026.43.0", "pub_date": "2026-10-23T09:30:39Z", "platforms": {
            "linux-x86_64": { "signature": "a", "url": "https://github.com/o/p/releases/latest/download/P_2026.43.0_amd64.AppImage.tar.gz" },
            "linux-x86_64-appimage": { "signature": "b", "url": "https://github.com/o/p/releases/latest/download/P_2026.43.0_amd64.AppImage" },
            "darwin-aarch64": { "signature": "c", "url": "https://github.com/o/p/releases/latest/download/P_universal.app.tar.gz" },
            "windows-x86_64-msi": { "signature": "d", "url": "https://github.com/o/p/releases/latest/download/P_2026.43.0_x64_en-US.msi" },
            "windows-x86_64-nsis": { "signature": "e", "url": "https://github.com/o/p/releases/latest/download/P_2026.43.0_x64-setup.nsis.zip" }
        } }))
        .unwrap();
        let listed = json!({ "assets": [{ "name": "P_2026.43.0_amd64.AppImage", "size": 7 }, { "name": "P_2026.43.0_x64-setup.nsis.zip", "size": 7 }] });
        let release = manifest.release("o/p", Some(&listed));
        if cfg!(target_os = "macos") {
            return assert!(release.is_none());
        }
        let release = release.unwrap();
        assert_eq!((release.version.as_str(), release.files[0].size), ("2026.43.0", Some(7)));
        assert_eq!(release.files[0].signature.as_deref(), Some(if cfg!(windows) { "e" } else { "b" }));
        assert_eq!(release.files.len(), if cfg!(windows) { 2 } else { 1 });
    }
}
