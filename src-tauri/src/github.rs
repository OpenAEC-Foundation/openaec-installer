//! Laatste releases ophalen.
//!
//! Tools met een publieke sleutel in de catalogus lezen eerst de `latest.json`
//! van hun release (zie `manifest.rs`): geen API-limiet, de versie staat er
//! expliciet in en elk bestand heeft een handtekening. Zonder sleutel leest de
//! installer de release uit het releasebestand (`FEED_URL`): één bestand met de
//! laatste release van elke tool, dat een workflow van deze repository elk
//! kwartier maakt met zijn eigen token (`scripts/build-feed.mjs`). Pas als dat
//! bestand ontbreekt, te oud is of de tool niet kent, valt het terug op de
//! GitHub API. Die mag zonder account 60 aanvragen per uur per netwerk; met
//! een aanvraag per tool raakte een kantoor met een paar gebruikers die snel
//! op.
//!
//! Nergens wordt de "latest"-markering van GitHub (`/releases/latest`) gevolgd:
//! die kan achterlopen bij de werkelijk nieuwste gepubliceerde release (een
//! release die eerst als prerelease/draft publishte, verplaatst de markering
//! niet), waardoor de installer een oude versie zou aanbieden (zoals in
//! open-planner-studio#1021). Het releasebestand en de API-route kiezen daarom
//! de nieuwste gepubliceerde release op publicatiedatum (`pick_latest_published`),
//! en bij een tool met sleutel wint het releasebestand boven een ouder
//! `latest.json`.
//!
//! Op de API-route wordt de versie uit de naam van het installer-asset geparst
//! in plaats van uit de tag: bij sommige repo's (bijv. monty-ifc-viewer v1.0.1)
//! wijkt de tag af van de daadwerkelijke bestandsversie. Welk asset gekozen
//! wordt hangt af van het platform: Windows-installers op Windows, AppImages op
//! Linux. De `.sig` naast het asset haalt de installer pas bij het installeren
//! op (zie `installer.rs`), zodat ook de terugvalroute gecontroleerd installeert.
//!
//! Naast het voorkeursasset (voor een nieuwe installatie) staan in `variants`
//! alle soorten setup van de release: een update moet dezelfde soort gebruiken
//! als de bestaande installatie, anders staat de tool er straks twee keer op.

use serde::{Deserialize, Serialize};

const USER_AGENT: &str = "OpenAEC-Installer (https://github.com/OpenAEC-Foundation)";

/// Het releasebestand op GitHub Pages; Pages en downloads tellen niet mee voor
/// de API-limiet. Voor een test te vervangen met `OPENAEC_RELEASE_FEED`.
const FEED_URL: &str = "https://openaec-foundation.github.io/openaec-installer/releases.json";

/// Een releasebestand ouder dan dit wordt genegeerd: dan werkt de workflow niet
/// meer en is de API betrouwbaarder.
const FEED_MAX_AGE_SECS: u64 = 6 * 60 * 60;

/// Het releasebestand: per repository ("eigenaar/naam", kleine letters) de
/// laatste release in de vorm van de GitHub API, of `null` zonder release.
#[derive(Debug, Deserialize)]
pub(crate) struct Feed {
    /// Wanneer het bestand gemaakt is (epoch-seconden).
    generated_unix: u64,
    releases: std::collections::HashMap<String, serde_json::Value>,
}

impl Feed {
    /// De release van een repository: `Some(None)` als die er geen heeft,
    /// `None` als het bestand de repository niet kent.
    fn release(&self, repo: &RepoRef) -> Option<Option<&serde_json::Value>> {
        let key = format!("{}/{}", repo.owner, repo.repo).to_ascii_lowercase();
        self.releases.get(&key).map(|v| (!v.is_null()).then_some(v))
    }

    fn fresh(&self, now_unix: u64) -> bool {
        now_unix.saturating_sub(self.generated_unix) <= FEED_MAX_AGE_SECS
    }
}

/// De verbinding met GitHub, voor controleren en downloaden. Blijft het stil, dan
/// geeft hij het op; anders wacht een controle of update voor altijd. De grens
/// geldt per stuk dat binnenkomt, dus een grote download mag zo lang duren als nodig.
pub fn client() -> Result<reqwest::Client, String> {
    client_with(std::time::Duration::from_secs(15))
}

fn client_with(silence: std::time::Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(silence)
        .read_timeout(silence)
        .build()
        .map_err(|e| format!("http client: {e}"))
}

/// Haal het releasebestand op; `None` als dat niet lukt of als het te oud is.
async fn fetch_feed(client: &reqwest::Client) -> Option<Feed> {
    let url = std::env::var("OPENAEC_RELEASE_FEED").unwrap_or_else(|_| FEED_URL.to_string());
    let resp = client
        .get(url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let feed: Feed = resp.json().await.ok()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    feed.fresh(now).then_some(feed)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRef {
    pub id: String,
    pub owner: String,
    pub repo: String,
    /// Publieke minisign-sleutel van de tool (base64, zoals in tauri.conf.json).
    #[serde(default)]
    pub pubkey: Option<String>,
    /// Begin van de naam van het installer-asset, voor een release met de
    /// setups van meerdere apps. Zonder prefix telt elk asset.
    #[serde(default)]
    pub asset_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub id: String,
    pub ok: bool,
    pub error: Option<String>,
    pub tag: Option<String>,
    /// Versie geparst uit de installer-assetnaam, met de tag als fallback.
    pub version: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub page_url: Option<String>,
    pub published_at: Option<String>,
    /// Bij `error = "rate_limited"`: wanneer de GitHub-limiet weer vrijgeeft
    /// (epoch-seconden, uit de x-ratelimit-reset header). Hiermee kan de app
    /// tonen wanneer het weer kan en tot dan onnodige pogingen overslaan.
    pub rate_limit_reset: Option<u64>,
    /// Handtekening van het asset (base64), als de release er een levert.
    pub signature: Option<String>,
    /// "manifest" (via latest.json), "feed" (via het releasebestand) of "api"
    /// (via de GitHub API).
    pub source: Option<&'static str>,
    /// Per soort setup het beste asset: "nsis", "nsisUser" (aparte
    /// per-gebruiker-setup), "msi" of "appimage".
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub kind: &'static str,
    pub asset_name: String,
    pub asset_url: String,
    pub signature: Option<String>,
}

pub async fn fetch_all(repos: Vec<RepoRef>) -> Vec<ReleaseInfo> {
    let client = match client() {
        Ok(c) => c,
        Err(e) => return repos.into_iter().map(|r| error_info(r.id, e.clone())).collect(),
    };

    let feed = fetch_feed(&client).await;
    let futures = repos.into_iter().map(|r| fetch_one(client.clone(), r, feed.as_ref()));
    futures_util::future::join_all(futures).await
}

async fn fetch_one(client: reqwest::Client, repo: RepoRef, feed: Option<&Feed>) -> ReleaseInfo {
    let feed_release = feed.and_then(|f| f.release(&repo));
    if repo.pubkey.is_some() {
        if let Ok(Some(manifest)) = crate::manifest::fetch(&client, &repo.owner, &repo.repo).await {
            if let Some(entry) = crate::manifest::pick(&manifest) {
                // `latest.json` volgt de "latest"-markering van GitHub, die achter
                // kan lopen (dan biedt de installer een oude versie aan, zoals in
                // open-planner-studio#1021). Het releasebestand kiest wél de
                // nieuwste gepubliceerde release: als die nieuwer is dan het
                // manifest, wint het feedbestand. De `.sig` naast het asset haalt
                // de installer daarna alsnog op bij het installeren.
                if let Some(Some(release)) = feed_release {
                    if release_is_newer(release, manifest.pub_date.as_deref()) {
                        return from_release(repo, release, "feed");
                    }
                }
                return from_manifest(&repo, &manifest, entry);
            }
        }
    }
    match feed_release {
        Some(Some(release)) => from_release(repo, release, "feed"),
        Some(None) => error_info(repo.id, "no_releases".into()),
        None => fetch_api(client, repo).await,
    }
}

/// Is deze release uit het feedbestand nieuwer dan `date` (RFC3339, bijv. de
/// `pub_date` van latest.json)? GitHub levert beide als "...Z", dus
/// lexicografisch vergelijken volstaat. Zonder datum in een van beide: nee.

fn release_is_newer(release: &serde_json::Value, date: Option<&str>) -> bool {
    match (release["published_at"].as_str(), date) {
        (Some(published), Some(other)) => published > other,
        _ => false,
    }
}

/// De nieuwste gepubliceerde release uit een lijst van de API: geen draft, geen
/// prerelease, op publicatiedatum (niet op API-volgorde).
fn pick_latest_published(json: &serde_json::Value) -> Option<&serde_json::Value> {
    json.as_array()?
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false) && !r["prerelease"].as_bool().unwrap_or(false))
        .max_by_key(|r| r["published_at"].as_str().unwrap_or_default().to_string())
}

fn from_manifest(
    repo: &RepoRef,
    manifest: &crate::manifest::Manifest,
    entry: &crate::manifest::PlatformEntry,
) -> ReleaseInfo {
    ReleaseInfo {
        id: repo.id.clone(),
        ok: true,
        error: None,
        tag: None,
        version: Some(manifest.version.trim_start_matches('v').to_string()),
        asset_name: Some(crate::manifest::file_name(&entry.url).to_string()),
        asset_url: Some(entry.url.clone()),
        asset_size: None,
        page_url: Some(format!(
            "https://github.com/{}/{}/releases/latest",
            repo.owner, repo.repo
        )),
        published_at: manifest.pub_date.clone(),
        rate_limit_reset: None,
        signature: Some(entry.signature.clone()),
        source: Some("manifest"),
        variants: crate::manifest::variants(manifest)
            .into_iter()
            .map(|(kind, e)| Variant {
                kind,
                asset_name: crate::manifest::file_name(&e.url).to_string(),
                asset_url: e.url.clone(),
                signature: Some(e.signature.clone()),
            })
            .collect(),
    }
}

async fn fetch_api(client: reqwest::Client, repo: RepoRef) -> ReleaseInfo {
    // Niet /releases/latest: die volgt de "latest"-markering van GitHub, die
    // achter kan lopen bij de nieuwste gepubliceerde release. Lijst in plaats
    // daarvan de releases en kies de nieuwste gepubliceerde (zie
    // `pick_latest_published`).
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases?per_page=10",
        repo.owner, repo.repo
    );
    let resp = match client.get(&url).send().await {
        Ok(r) => r,
        Err(e) => return error_info(repo.id, format!("netwerk: {e}")),
    };

    match resp.status().as_u16() {
        200 => {}
        404 => return error_info(repo.id, "no_releases".into()),
        403 | 429 => {
            // GitHub stuurt mee wanneer de limiet weer vrijgeeft; die geven we
            // door zodat de app dat kan tonen en tot dan niet opnieuw probeert.
            let reset = resp
                .headers()
                .get("x-ratelimit-reset")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            let mut info = error_info(repo.id, "rate_limited".into());
            info.rate_limit_reset = reset;
            return info;
        }
        s => return error_info(repo.id, format!("http {s}")),
    }

    let json: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => return error_info(repo.id, format!("json: {e}")),
    };
    match pick_latest_published(&json) {
        Some(release) => from_release(repo, release, "api"),
        None => error_info(repo.id, "no_releases".into()),
    }
}

/// Een release in de vorm van de GitHub API, uit de API of uit het releasebestand.
fn from_release(repo: RepoRef, json: &serde_json::Value, source: &'static str) -> ReleaseInfo {
    let tag = json["tag_name"].as_str().map(str::to_string);
    let page_url = json["html_url"].as_str().map(str::to_string);
    let published_at = json["published_at"].as_str().map(str::to_string);

    let prefix = repo.asset_prefix.as_deref().map(str::to_ascii_lowercase);
    let assets: Vec<serde_json::Value> = json["assets"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|a| match (&prefix, a["name"].as_str()) {
            (Some(p), Some(name)) => name.to_ascii_lowercase().starts_with(p.as_str()),
            _ => true,
        })
        .collect();
    let best = assets
        .iter()
        .filter_map(|a| {
            let name = a["name"].as_str()?;
            let score = score_asset(name)?;
            Some((score, name.to_string(), a))
        })
        .max_by_key(|(score, _, _)| *score);

    let (asset_name, asset_url, asset_size) = match &best {
        Some((_, name, a)) => (
            Some(name.clone()),
            a["browser_download_url"].as_str().map(str::to_string),
            a["size"].as_u64(),
        ),
        None => (None, None, None),
    };

    let version = asset_name
        .as_deref()
        .and_then(extract_version)
        .or_else(|| tag.as_deref().map(|t| t.trim_start_matches('v').to_string()));

    let variants = api_variants(&assets);

    ReleaseInfo {
        id: repo.id,
        ok: true,
        error: None,
        tag,
        version,
        asset_name,
        asset_url,
        asset_size,
        page_url,
        published_at,
        rate_limit_reset: None,
        signature: None,
        source: Some(source),
        variants,
    }
}

/// Per soort setup het asset met de hoogste score.
fn api_variants(assets: &[serde_json::Value]) -> Vec<Variant> {
    let mut best: Vec<(u32, Variant)> = Vec::new();
    for a in assets {
        let (Some(name), Some(url)) = (a["name"].as_str(), a["browser_download_url"].as_str()) else {
            continue;
        };
        let (Some(score), Some(kind)) = (score_asset(name), variant_kind(name)) else {
            continue;
        };
        let variant = Variant {
            kind,
            asset_name: name.to_string(),
            asset_url: url.to_string(),
            signature: None,
        };
        match best.iter_mut().find(|(_, v)| v.kind == kind) {
            Some(slot) if slot.0 < score => *slot = (score, variant),
            Some(_) => {}
            None => best.push((score, variant)),
        }
    }
    best.into_iter().map(|(_, v)| v).collect()
}

/// Soort setup volgens de bestandsnaam. Een aparte per-gebruiker-setup heet
/// bij deze tools `…_user-setup.exe`; de gewone `-setup.exe` is dan de
/// systeembrede. Heeft een release alleen `-setup.exe`, dan is dat de enige
/// NSIS-setup en past hij bij elke NSIS-installatie van die tool.
fn variant_kind(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    if n.ends_with(".appimage") {
        Some("appimage")
    } else if n.ends_with(".msi") {
        Some("msi")
    } else if n.contains("user-setup") {
        Some("nsisUser")
    } else if n.ends_with("setup.exe") {
        Some("nsis")
    } else {
        None
    }
}

/// Kies het juiste asset voor het huidige platform. `cfg!` in plaats van
/// `#[cfg]` zodat alle scorers op elk platform meecompileren en getest worden.
fn score_asset(name: &str) -> Option<u32> {
    if cfg!(target_os = "linux") {
        score_linux_asset(name)
    } else if cfg!(target_os = "macos") {
        // macOS-installatie is nog niet geïmplementeerd; geen asset kiezen
        // betekent dat de app netjes "geen installer" toont.
        None
    } else {
        score_windows_asset(name)
    }
}

/// Voorkeursvolgorde voor Linux: alleen AppImages — die kan de app zelf
/// beheren (plaatsen, uitvoerbaar maken, starten) zonder beheerdersrechten.
/// .deb vergt root en dpkg en valt daarom af; None = geen bruikbaar asset.
fn score_linux_asset(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    if !n.ends_with(".appimage") {
        return None;
    }
    // Alleen x86-64; ARM-builds zouden op een gewone desktop niet starten.
    if ["aarch64", "arm64", "armv7", "armhf", "i386", "i686"]
        .iter()
        .any(|a| n.contains(a))
    {
        return None;
    }
    let x64 = n.contains("x64") || n.contains("x86_64") || n.contains("amd64");
    Some(if x64 { 100 } else { 90 })
}

/// Voorkeursvolgorde voor Windows-installers; None = geen installer-asset.
fn score_windows_asset(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    if n.ends_with(".sig") || n.ends_with(".sha256") || n.ends_with(".zip") || n.ends_with(".json")
    {
        return None;
    }
    // Een ARM-installer start niet op een x64-pc: msiexec weigert hem met 1633.
    // Open CAD Studio levert naast de x86_64-MSI ook een windows-arm64-MSI; die
    // scoorde gelijk en won dan als laatste in de lijst.
    if !cfg!(target_arch = "aarch64") && ["arm64", "aarch64", "armv7", "armhf"].iter().any(|a| n.contains(a)) {
        return None;
    }
    let x64 = n.contains("x64") || n.contains("x86_64") || n.contains("amd64");
    if n.ends_with("-setup.exe") || n.ends_with("_setup.exe") {
        // Voorkeur voor de per-gebruiker-installer: die vraagt geen
        // beheerdersrechten (geen UAC) en vermijdt zo ERROR_ELEVATION_REQUIRED
        // (os error 740). Past bij een tool die apps voor de huidige gebruiker
        // installeert. Valt terug op de systeem-installer als die er niet is.
        // Binnen dezelfde installer-klasse blijft x64 altijd boven niet-x64,
        // zodat architectuur nooit door install-scope wordt omgedraaid.
        if n.contains("user-setup") {
            return Some(if x64 { 110 } else { 95 });
        }
        return if x64 { Some(100) } else { Some(85) };
    }
    if n.ends_with(".msi") {
        return if x64 || n.contains("windows") {
            Some(60)
        } else {
            Some(50)
        };
    }
    None
}

/// Zoek een versienummer (minimaal `x.y`) in een assetnaam,
/// bijv. "Open.Frame.Studio_0.5.2_x64-setup.exe" → "0.5.2".
/// Ook gebruikt door de Linux-detectie om de versie uit een
/// geïnstalleerde AppImage-bestandsnaam te halen.
pub(crate) fn extract_version(name: &str) -> Option<String> {
    name.split(['_', '-'])
        .map(|t| t.trim_start_matches('v').trim_start_matches('V'))
        .find(|t| {
            !t.is_empty()
                && t.contains('.')
                && t.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        })
        .map(str::to_string)
}

fn error_info(id: String, error: String) -> ReleaseInfo {
    ReleaseInfo {
        id,
        ok: false,
        error: Some(error),
        tag: None,
        version: None,
        asset_name: None,
        asset_url: None,
        asset_size: None,
        page_url: None,
        published_at: None,
        rate_limit_reset: None,
        signature: None,
        source: None,
        variants: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Een server die de verbinding aanneemt en dan niets zegt, hield de controle
    /// voor altijd vast.
    #[test]
    fn a_silent_server_does_not_hold_the_check() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        tauri::async_runtime::block_on(async {
            let client = client_with(std::time::Duration::from_millis(200)).unwrap();
            let start = std::time::Instant::now();
            let limit = std::time::Duration::from_secs(10);
            assert!(client.get(url).timeout(limit).send().await.is_err());
            assert!(start.elapsed() < limit / 2, "de controle bleef hangen");
        });
    }

    #[test]
    fn parses_version_from_tauri_asset() {
        assert_eq!(
            extract_version("Open.Frame.Studio_0.5.2_x64-setup.exe").as_deref(),
            Some("0.5.2")
        );
        assert_eq!(
            extract_version("Open.Planner.Studio_2026.7.10_x64-setup.exe").as_deref(),
            Some("2026.7.10")
        );
        assert_eq!(
            extract_version("OpenCADStudio-v0.8.0-windows-x86_64-installer.msi").as_deref(),
            Some("0.8.0")
        );
        assert_eq!(extract_version("latest.json"), None);
    }

    #[test]
    fn prefers_user_setup_to_avoid_elevation() {
        let system = score_windows_asset("Open.PDF.Studio_1.67.0_x64-setup.exe");
        let user = score_windows_asset("Open.PDF.Studio_1.67.0_x64_user-setup.exe");
        let msi = score_windows_asset("Open.PDF.Studio_1.67.0_x64_en-US.msi");
        // De per-gebruiker-installer (geen UAC) wint van de systeem-installer,
        // die weer van de msi wint.
        assert!(user > system && system > msi && msi.is_some());
        assert_eq!(score_windows_asset("Open.PDF.Studio_1.67.0_x64-setup.exe.sig"), None);
        assert_eq!(score_windows_asset("Open.2D.Studio_0.35.0_amd64.AppImage"), None);
    }

    #[test]
    fn lists_one_setup_per_kind() {
        let assets: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
                { "name": "Open.PDF.Studio_2026.43.4_x64-setup.exe", "browser_download_url": "https://github.com/a/b/releases/download/v1/Open.PDF.Studio_2026.43.4_x64-setup.exe" },
                { "name": "Open.PDF.Studio_2026.43.4_x64-setup.exe.sig", "browser_download_url": "https://github.com/a/b/releases/download/v1/Open.PDF.Studio_2026.43.4_x64-setup.exe.sig" },
                { "name": "Open.PDF.Studio_2026.43.4_x64_user-setup.exe", "browser_download_url": "https://github.com/a/b/releases/download/v1/Open.PDF.Studio_2026.43.4_x64_user-setup.exe" },
                { "name": "Open.PDF.Studio_2026.43.4_x64_en-US.msi", "browser_download_url": "https://github.com/a/b/releases/download/v1/Open.PDF.Studio_2026.43.4_x64_en-US.msi" },
                { "name": "Open.PDF.Studio_2026.43.4_x86_en-US.msi", "browser_download_url": "https://github.com/a/b/releases/download/v1/Open.PDF.Studio_2026.43.4_x86_en-US.msi" },
                { "name": "Open.PDF.Studio_2026.43.4_amd64.AppImage", "browser_download_url": "https://github.com/a/b/releases/download/v1/Open.PDF.Studio_2026.43.4_amd64.AppImage" },
                { "name": "latest.json", "browser_download_url": "https://github.com/a/b/releases/download/v1/latest.json" }
            ]"#,
        )
        .unwrap();
        let variants = api_variants(&assets);
        let name = |kind: &str| variants.iter().find(|v| v.kind == kind).map(|v| v.asset_name.as_str());
        if cfg!(target_os = "linux") {
            assert_eq!(name("appimage"), Some("Open.PDF.Studio_2026.43.4_amd64.AppImage"));
            assert_eq!(variants.len(), 1);
        } else if cfg!(windows) {
            assert_eq!(name("nsis"), Some("Open.PDF.Studio_2026.43.4_x64-setup.exe"));
            assert_eq!(name("nsisUser"), Some("Open.PDF.Studio_2026.43.4_x64_user-setup.exe"));
            // x64 wint van x86 binnen dezelfde soort.
            assert_eq!(name("msi"), Some("Open.PDF.Studio_2026.43.4_x64_en-US.msi"));
            assert_eq!(variants.len(), 3);
        }
    }

    #[test]
    fn asset_prefix_picks_one_app_from_a_suite_release() {
        // Open Office Studio levert de setups van al zijn apps in één release.
        let release = serde_json::json!({
            "tag_name": "v2026.46.2",
            "assets": [
                { "name": "Open.Database.Studio_2026.46.2_x64-setup.exe", "browser_download_url": "https://x/Open.Database.Studio_2026.46.2_x64-setup.exe" },
                { "name": "Open.Office.Studio_2026.46.2_x64-setup.exe", "browser_download_url": "https://x/Open.Office.Studio_2026.46.2_x64-setup.exe" },
                { "name": "Open.Writer.Studio_2026.46.2_x64-setup.exe", "browser_download_url": "https://x/Open.Writer.Studio_2026.46.2_x64-setup.exe" },
                { "name": "Open.Database.Studio_2026.46.2_amd64.AppImage", "browser_download_url": "https://x/Open.Database.Studio_2026.46.2_amd64.AppImage" },
                { "name": "Open.Office.Studio_2026.46.2_amd64.AppImage", "browser_download_url": "https://x/Open.Office.Studio_2026.46.2_amd64.AppImage" }
            ]
        });
        let repo = RepoRef {
            id: "open-office-studio".into(),
            owner: "OpenAEC-Foundation".into(),
            repo: "open-office-studio".into(),
            pubkey: None,
            asset_prefix: Some("open.office.studio_".into()),
        };
        let info = from_release(repo, &release, "api");
        assert_eq!(info.version.as_deref(), Some("2026.46.2"));
        if cfg!(windows) {
            assert_eq!(info.asset_name.as_deref(), Some("Open.Office.Studio_2026.46.2_x64-setup.exe"));
        } else if cfg!(target_os = "linux") {
            assert_eq!(info.asset_name.as_deref(), Some("Open.Office.Studio_2026.46.2_amd64.AppImage"));
        }
        assert!(info.variants.iter().all(|v| v.asset_name.starts_with("Open.Office.Studio_")));
    }

    #[test]
    fn reads_releases_from_the_feed() {
        let feed: Feed = serde_json::from_str(
            r#"{
                "generated_unix": 1000,
                "releases": {
                    "openaec-foundation/open-calc-studio": {
                        "tag_name": "v0.13.0",
                        "html_url": "https://github.com/OpenAEC-Foundation/open-calc-studio/releases/tag/v0.13.0",
                        "published_at": "2026-10-20T10:00:00Z",
                        "assets": [
                            { "name": "Open.Calc.Studio_0.13.0_x64-setup.exe", "browser_download_url": "https://github.com/OpenAEC-Foundation/open-calc-studio/releases/download/v0.13.0/Open.Calc.Studio_0.13.0_x64-setup.exe", "size": 5 },
                            { "name": "Open.Calc.Studio_0.13.0_amd64.AppImage", "browser_download_url": "https://github.com/OpenAEC-Foundation/open-calc-studio/releases/download/v0.13.0/Open.Calc.Studio_0.13.0_amd64.AppImage", "size": 9 }
                        ]
                    },
                    "openaec-foundation/open-frame-studio": null
                }
            }"#,
        )
        .unwrap();
        let repo = |owner: &str, name: &str| RepoRef { id: name.to_lowercase(), owner: owner.into(), repo: name.into(), pubkey: None, asset_prefix: None };

        // Hoofdletters in de catalogus maken niet uit.
        let calc = feed.release(&repo("OpenAEC-Foundation", "Open-Calc-Studio")).unwrap().unwrap();
        let info = from_release(repo("OpenAEC-Foundation", "open-calc-studio"), calc, "feed");
        assert!(info.ok);
        assert_eq!(info.source, Some("feed"));
        assert_eq!(info.version.as_deref(), Some("0.13.0"));
        if cfg!(windows) {
            assert_eq!(info.asset_name.as_deref(), Some("Open.Calc.Studio_0.13.0_x64-setup.exe"));
        }

        // `null`: geen release; ontbreekt de tool, dan de API.
        assert!(matches!(feed.release(&repo("OpenAEC-Foundation", "open-frame-studio")), Some(None)));
        assert!(feed.release(&repo("OpenAEC-Foundation", "open-pdf-studio")).is_none());

        assert!(feed.fresh(1000 + FEED_MAX_AGE_SECS));
        assert!(!feed.fresh(1001 + FEED_MAX_AGE_SECS));
    }

    #[test]
    fn picks_the_newest_published_release_from_the_api_list() {
        // Geen /releases/latest (de "latest"-markering kan achterlopen): kies
        // zelf de nieuwste gepubliceerde release, prereleases en drafts niet mee.
        let list = serde_json::json!([
            { "tag_name": "v2026.48.0", "draft": false, "prerelease": false, "published_at": "2026-11-23T08:41:23Z" },
            { "tag_name": "v2026.49.0-rc", "draft": false, "prerelease": true, "published_at": "2026-11-28T09:00:00Z" },
            { "tag_name": "v2026.49.0", "draft": true, "prerelease": false, "published_at": "2026-11-29T09:00:00Z" },
            { "tag_name": "v2026.44.0", "draft": false, "prerelease": false, "published_at": "2026-10-31T11:41:03Z" }
        ]);
        assert_eq!(pick_latest_published(&list).unwrap()["tag_name"], "v2026.48.0");
        // Sorteert op publicatiedatum, niet op API-volgorde.
        let out_of_order = serde_json::json!([
            { "tag_name": "v-old", "draft": false, "prerelease": false, "published_at": "2026-10-31T11:41:03Z", "created_at": "2026-11-20T00:00:00Z" },
            { "tag_name": "v-new", "draft": false, "prerelease": false, "published_at": "2026-11-17T04:29:30Z", "created_at": "2026-11-01T00:00:00Z" }
        ]);
        assert_eq!(pick_latest_published(&out_of_order).unwrap()["tag_name"], "v-new");
        assert!(pick_latest_published(&serde_json::json!([])).is_none());
        assert!(pick_latest_published(&serde_json::json!({})).is_none());
        assert!(pick_latest_published(&serde_json::json!([{ "tag_name": "v1", "draft": true }])).is_none());
    }

    #[test]
    fn feed_wins_over_a_stale_manifest() {
        // latest.json volgt de "latest"-markering van GitHub; als die achterloopt
        // (zoals bij open-planner-studio in #1021), is de feed-release nieuwer.
        let release = serde_json::json!({ "tag_name": "v2026.47.0", "published_at": "2026-11-17T04:29:30Z" });
        assert!(release_is_newer(&release, Some("2026-10-31T11:41:03Z")));
        assert!(!release_is_newer(&release, Some("2026-11-23T08:41:23Z")));
        assert!(!release_is_newer(&release, None));
        // Zonder published_at in het feedbestand wint het manifest.
        assert!(!release_is_newer(&serde_json::json!({ "tag_name": "v1" }), Some("2026-01-01T00:00:00Z")));
    }

    #[test]
    fn windows_never_picks_an_arm_installer_on_x64() {
        // Zoals de release v2026.44 van Open CAD Studio: alleen MSI's, voor twee architecturen.
        let x64 = score_windows_asset("OpenCADStudio-v2026.44-windows-x86_64-installer.msi");
        let arm = score_windows_asset("OpenCADStudio-v2026.44-windows-arm64-installer.msi");
        if cfg!(target_arch = "aarch64") {
            assert!(arm.is_some());
        } else {
            assert!(x64.is_some());
            assert_eq!(arm, None);
            assert_eq!(score_windows_asset("App_1.0.0_aarch64-setup.exe"), None);
        }
        // Een draagbare exe is geen installer.
        assert_eq!(score_windows_asset("OpenCADStudio-v2026.44-windows-x86_64-portable.exe"), None);
    }

    #[test]
    fn linux_picks_only_x86_64_appimages() {
        // AppImage wint; Windows-installers en .deb (root vereist) vallen af.
        assert!(score_linux_asset("Open.2D.Studio_0.35.0_amd64.AppImage").is_some());
        assert!(score_linux_asset("OpenAEC.Installer_0.1.6_x86_64.AppImage").is_some());
        assert_eq!(score_linux_asset("Open.2D.Studio_0.35.0_amd64.deb"), None);
        assert_eq!(score_linux_asset("Open.PDF.Studio_1.67.0_x64-setup.exe"), None);
        assert_eq!(score_linux_asset("Open.2D.Studio_0.35.0_amd64.AppImage.sig"), None);
        // ARM- en 32-bits-builds starten niet op een x86-64-desktop.
        assert_eq!(score_linux_asset("Open.2D.Studio_0.35.0_aarch64.AppImage"), None);
        assert_eq!(score_linux_asset("Open.2D.Studio_0.35.0_i386.AppImage"), None);
    }

    #[test]
    fn handles_appimage_names_with_spaces() {
        // Tauri leidt de bestandsnaam af van productName, dus een tool met
        // spaties in zijn naam levert een asset met spaties op.
        let name = "Open 3D Studio_0.8.0_amd64.AppImage";
        assert!(score_linux_asset(name).is_some());
        assert_eq!(extract_version(name).as_deref(), Some("0.8.0"));
    }
}
