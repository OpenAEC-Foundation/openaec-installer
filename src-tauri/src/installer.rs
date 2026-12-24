//! Installer-assets downloaden (met voortgang-events) en installeren,
//! en geïnstalleerde tools opstarten.
//!
//! Windows: bij een nieuwe installatie wordt de gedownloade setup gestart en
//! doorloopt de gebruiker de setup-UI. Een update (`update`) draait stil, met
//! dezelfde soort setup als de bestaande installatie, nadat de gebruiker de
//! tool zelf heeft gesloten, en zet hem daarna weer aan. Linux: de AppImage wordt direct geïnstalleerd (zie `linux.rs`);
//! er is geen setup-UI. Het verschil wordt via `InstallOutcome.mode` aan de
//! frontend doorgegeven zodat die de juiste melding toont.
//!
//! Heeft de tool een publieke sleutel in de catalogus, dan loopt de controle
//! van de handtekening mee met het downloaden (zie `signature.rs`). Ontbreekt
//! de handtekening of klopt hij niet, dan wordt er niets gestart. Een
//! `.nsis.zip` (het oudere updateformaat van Tauri) wordt na die controle
//! uitgepakt tot de setup die erin zit.
//!
//! Downloads landen in de eigen app-map (`%LOCALAPPDATA%\OpenAEC\installer\downloads`),
//! niet in `%TEMP%`: een virusscanner ziet een exe die uit %TEMP% wordt gestart
//! extra scherp (downloader-patroon, o.a. `Trojan:Win32/Suschil!rfn`). De URL
//! moet ook een release-asset van de eigen repository van de tool zijn
//! (`https://github.com/<owner>/<repo>/releases/…`). Vóór het starten controleert
//! Windows de Authenticode-handtekening van het gedownloade `.exe`/`.msi`
//! (zie `authenticode.rs`).

use serde::Serialize;
use tauri::Emitter;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    pub path: String,
    /// "ranInstaller" — setup-UI gestart (Windows);
    /// "installed" — direct geïnstalleerd, klaar voor gebruik (Linux);
    /// "selfReplaced" — eigen AppImage vervangen, herstart nodig (Linux).
    pub mode: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    id: String,
    downloaded: u64,
    total: Option<u64>,
    done: bool,
}

/// Download het asset naar de eigen app-map en installeer het daarna op de
/// manier die bij het platform past.
pub async fn download_and_run(
    app: tauri::AppHandle,
    id: String,
    repo: String,
    url: String,
    file_name: String,
    display_name: Option<String>,
    signature: Option<String>,
    pubkey: Option<String>,
    allow_unsigned: bool,
) -> Result<InstallOutcome, String> {
    let target = download_verified(&app, &id, &repo, &url, &file_name, signature, pubkey, allow_unsigned).await?;
    if id == "openaec-installer" {
        // Zo merken de tools niet dat de installer tijdens het bijwerken even weg is.
        crate::ai::announce();
    }
    let mode = run_installer(&id, display_name.as_deref(), &target)?;
    Ok(InstallOutcome {
        path: target.to_string_lossy().into_owned(),
        mode,
    })
}

/// Mag `url` als download dienen voor de tool met repository `repo`?
/// Alleen release-assets van die ene repository, via https.
pub(crate) fn url_allowed(repo: &str, url: &str) -> bool {
    let prefix = format!("https://github.com/{}/releases/", repo.trim().to_ascii_lowercase());
    url.to_ascii_lowercase().starts_with(&prefix)
}

/// Map voor downloads: de eigen app-map, niet %TEMP% (zie de module-docs).
fn download_dir() -> std::path::PathBuf {
    crate::launch::state_dir()
        .map(|d| d.join("downloads"))
        .unwrap_or_else(|| std::env::temp_dir().join("openaec-installer"))
}

/// Download met voortgang naar de app-map, met de controle van de
/// handtekening onderweg. Geeft het pad van de uitvoerbare setup terug (een
/// `.nsis.zip` is dan al uitgepakt en ook daarop is de Authenticode-controle
/// gedaan).
#[allow(clippy::too_many_arguments)]
async fn download_verified(
    app: &tauri::AppHandle,
    id: &str,
    repo: &str,
    url: &str,
    file_name: &str,
    signature: Option<String>,
    pubkey: Option<String>,
    allow_unsigned: bool,
) -> Result<std::path::PathBuf, String> {
    // Alleen release-assets van de eigen repository van de tool toestaan.
    if !url_allowed(repo, url) {
        return Err("Alleen downloads van de releasepagina van deze tool zijn toegestaan.".into());
    }
    // Geen padscheiders in de bestandsnaam.
    if file_name.contains('/') || file_name.contains('\\') || file_name.contains("..") {
        return Err("Ongeldige bestandsnaam.".into());
    }

    let client = crate::github::client()?;

    // Een tool met sleutel installeert alleen met een kloppende handtekening.
    // Via de API-route komt die uit de `.sig` naast het asset.
    let signature = match (&pubkey, signature) {
        (Some(_), None) => fetch_signature(&client, &format!("{url}.sig")).await?,
        (_, signature) => signature,
    };
    let check = match (pubkey.as_deref(), signature.as_deref()) {
        (Some(key), Some(sig)) => Some(crate::signature::Check::new(key, sig)?),
        (Some(_), None) => {
            return Err("Deze release heeft geen handtekening; er is niets gedownload of geïnstalleerd.".into())
        }
        (None, _) => None,
    };
    let mut verifier = check.as_ref().map(|c| c.verifier()).transpose()?;

    let dir = download_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("downloadmap: {e}"))?;
    let target = dir.join(file_name);

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(download_error)?
        .error_for_status()
        .map_err(download_error)?;

    let total = resp.content_length();
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;
    let mut file = std::fs::File::create(&target).map_err(|e| format!("bestand: {e}"))?;

    use futures_util::StreamExt;
    use std::io::Write;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(download_error)?;
        file.write_all(&chunk).map_err(|e| format!("bestand: {e}"))?;
        if let Some(v) = verifier.as_mut() {
            v.update(&chunk);
        }
        downloaded += chunk.len() as u64;
        // Niet elke chunk een event — throttle op 512 kB.
        if downloaded - last_emit >= 512 * 1024 {
            last_emit = downloaded;
            let _ = app.emit(
                "download-progress",
                DownloadProgress {
                    id: id.to_string(),
                    downloaded,
                    total,
                    done: false,
                },
            );
        }
    }
    drop(file);

    let _ = app.emit(
        "download-progress",
        DownloadProgress {
            id: id.to_string(),
            downloaded,
            total,
            done: true,
        },
    );

    let mut minisign_verified = false;
    if let Some(mut v) = verifier {
        if v.finalize().is_err() {
            let _ = std::fs::remove_file(&target);
            return Err("De handtekening klopt niet; het bestand is verwijderd en er is niets geïnstalleerd.".into());
        }
        minisign_verified = true;
    }

    let target = if file_name.to_ascii_lowercase().ends_with(".nsis.zip") {
        unpack_setup(&target, &dir)?
    } else {
        target
    };

    // Vóór het starten: op Windows moet een gedownloade .exe/.msi een geldige
    // Authenticode-handtekening hebben (of een kloppende minisign-controle /
    // expliciete opt-out in de catalogus). Anders weggooien en weigeren.
    let ext = target
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(ext.as_str(), "exe" | "msi") {
        if let Err(e) = crate::authenticode::gate(&target, minisign_verified, allow_unsigned) {
            let _ = std::fs::remove_file(&target);
            return Err(e);
        }
    }
    Ok(target)
}

/// Wat er misging bij het downloaden, zonder het lange adres.
fn download_error(e: reqwest::Error) -> String {
    match e.status() {
        Some(status) => format!("GitHub gaf een fout ({}). Probeer het later opnieuw.", status.as_u16()),
        None => "Geen verbinding met GitHub. Kijk of je internet hebt en probeer het opnieuw.".into(),
    }
}

/// Een `.sig` is een gewone download (geen API-aanroep). Ontbreekt hij, dan
/// blijft de handtekening leeg en weigert de installatie. Geen internet is iets
/// anders dan geen handtekening.
async fn fetch_signature(client: &reqwest::Client, url: &str) -> Result<Option<String>, String> {
    let resp = client.get(url).send().await.map_err(download_error)?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let text = resp.error_for_status().map_err(download_error)?.text().await.map_err(download_error)?;
    let text = text.trim();
    Ok((!text.is_empty()).then(|| text.to_string()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOutcome {
    /// "updated" — stil bijgewerkt (Windows);
    /// "installed" — AppImage vervangen (Linux);
    /// "open" — niets gedaan, want de tool staat open (alleen met `When::Closed`).
    pub mode: &'static str,
    /// De tool draaide voor de update en is daarna weer gestart.
    pub relaunched: bool,
    /// msiexec meldde dat Windows opnieuw moet opstarten (code 3010).
    pub restart_required: bool,
    /// De installatie onder de oude naam van de tool is na de update verwijderd.
    pub removed_legacy: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdatePhase {
    id: String,
    /// "waiting" — wacht tot de gebruiker de tool sluit;
    /// "installing" — de setup draait stil.
    phase: &'static str,
}

/// Wie om de update vroeg, bepaalt wat er gebeurt als de tool openstaat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum When {
    /// Iemand klikte in de installer: wacht tot de tool dicht is, en open haar
    /// daarna weer als ze openstond.
    Asked,
    /// Iemand klikte in de tool zelf op Bijwerken. Die sluit zich dan, dus ze moet
    /// daarna altijd weer open, ook als het bijwerken mislukt.
    FromApp,
    /// Vanzelf, op de achtergrond: alleen als de tool dicht is.
    Closed,
}

/// Werk een geïnstalleerde tool bij met een setup van dezelfde soort
/// (`kind`: "nsis", "nsisUser" of "msi"; "appimage" op Linux).
///
/// Volgorde: eerst downloaden en controleren terwijl de tool gewoon openblijft.
/// Draait hij, dan wacht de installer tot de gebruiker hem zelf sluit: een
/// stille Tauri-setup zou hem anders geforceerd afsluiten, en dan gaat niet
/// opgeslagen werk verloren. Daarna draait de setup stil in updatemodus, en
/// een tool die openstond gaat weer open.
#[allow(clippy::too_many_arguments)]
pub async fn update(
    app: tauri::AppHandle,
    id: String,
    repo: String,
    url: String,
    file_name: String,
    display_name: Option<String>,
    signature: Option<String>,
    pubkey: Option<String>,
    allow_unsigned: bool,
    kind: String,
    exe_path: Option<String>,
    legacy_uninstall: Option<String>,
    when: When,
) -> Result<UpdateOutcome, String> {
    let exe = exe_path.clone();
    let result = update_copy(app, id, repo, url, file_name, display_name, signature, pubkey, allow_unsigned, kind, exe_path, legacy_uninstall, when).await;
    if let (When::FromApp, Err(_), Some(exe)) = (when, &result, exe) {
        // De tool sloot zich voor deze update; laat iemand niet zonder zitten.
        if !is_running(&exe) {
            let _ = launch(&exe);
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
async fn update_copy(
    app: tauri::AppHandle,
    id: String,
    repo: String,
    url: String,
    file_name: String,
    display_name: Option<String>,
    signature: Option<String>,
    pubkey: Option<String>,
    allow_unsigned: bool,
    kind: String,
    exe_path: Option<String>,
    legacy_uninstall: Option<String>,
    when: When,
) -> Result<UpdateOutcome, String> {
    let open = UpdateOutcome { mode: "open", relaunched: false, restart_required: false, removed_legacy: false };
    let exe = exe_path.filter(|p| std::path::Path::new(p).is_file());
    // Zonder bekend programma is niet te zien of de tool openstaat.
    if when == When::Closed && exe.as_deref().is_none_or(is_running) {
        return Ok(open);
    }
    clear_cancel(&id);
    let setup = download_verified(&app, &id, &repo, &url, &file_name, signature, pubkey, allow_unsigned).await?;

    if kind == "appimage" {
        // Een draaiende AppImage mag vervangen worden: het proces houdt het
        // oude bestand vast tot het stopt.
        if let (When::FromApp, Some(exe)) = (when, exe.clone()) {
            wait_closed(&app, &id, exe).await?;
        }
        let mode = run_installer(&id, display_name.as_deref(), &setup)?;
        let relaunched = when == When::FromApp && launch_appimage(&id);
        return Ok(UpdateOutcome { mode, relaunched, restart_required: false, removed_legacy: false });
    }

    let silent = silent_command(&kind, &setup)?;
    let (pause_id, pause_exe) = (id.clone(), exe.clone());
    let _pause = tauri::async_runtime::spawn_blocking(move || crate::ai::pause(&pause_id, pause_exe.as_slice()))
        .await
        .map_err(|e| format!("wachten: {e}"))?;
    let was_running = exe.as_deref().is_some_and(is_running);
    if was_running && when == When::Closed {
        // Geopend tijdens het downloaden.
        return Ok(open);
    }
    if let (true, Some(exe)) = (was_running, exe.clone()) {
        wait_closed(&app, &id, exe).await?;
    }

    let _ = app.emit("update-phase", UpdatePhase { id: id.clone(), phase: "installing" });
    let code = tauri::async_runtime::spawn_blocking(move || process::run_and_wait(&silent.0, &silent.1))
        .await
        .map_err(|e| format!("setup: {e}"))??;
    let restart_required = setup_result(&kind, code)?;

    // Stond de tool er onder een oude naam op, dan staat de nieuwe versie nu als
    // aparte app naast de oude. Die oude ruimen we stil op; app-gegevens en
    // instellingen blijven staan. Lukt dat niet, dan blijft de update geslaagd.
    let removed_legacy = match legacy_uninstall {
        Some(cmd) => tauri::async_runtime::spawn_blocking(move || remove_legacy(&cmd))
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false),
        None => false,
    };

    // De oude exe bestaat na het opruimen niet meer: dan niet herstarten.
    let reopen = was_running || when == When::FromApp;
    let relaunched = reopen && !removed_legacy && exe.as_deref().is_some_and(|p| launch(p).is_ok());
    Ok(UpdateOutcome { mode: "updated", relaunched, restart_required, removed_legacy })
}

/// Wacht tot de gebruiker de tool sluit, en laat dat zolang op het scherm zien.
async fn wait_closed(app: &tauri::AppHandle, id: &str, exe: String) -> Result<(), String> {
    if !is_running(&exe) {
        return Ok(());
    }
    let _ = app.emit("update-phase", UpdatePhase { id: id.to_string(), phase: "waiting" });
    let id = id.to_string();
    tauri::async_runtime::spawn_blocking(move || wait_until_closed(&id, &exe)).await.map_err(|e| format!("wachten: {e}"))?
}

/// Open de AppImage die net is neergezet; haar bestandsnaam bevat de versie.
#[cfg(target_os = "linux")]
fn launch_appimage(id: &str) -> bool {
    crate::linux::newest(id).is_some_and(|path| launch(&path).is_ok())
}

#[cfg(not(target_os = "linux"))]
fn launch_appimage(_id: &str) -> bool {
    false
}

/// Verwijder elke installatie van een tool. Hoe dat moet, zoekt de backend zelf
/// op in het register of de AppImage-map. App-gegevens blijven staan.
pub async fn uninstall(query: crate::registry::ToolQuery) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || uninstall_all(&query))
        .await
        .map_err(|e| format!("verwijderen: {e}"))?
}

fn uninstall_all(query: &crate::registry::ToolQuery) -> Result<(), String> {
    let found = crate::registry::scan(std::slice::from_ref(query));
    let Some(tool) = found.first() else {
        return Err("De tool is niet geïnstalleerd.".into());
    };
    // Zonder bekend programma is niet te zien of de tool openstaat. Windows
    // Installer (MSI) bewaakt dat zelf; een andere uninstaller laat dan half werk achter.
    let blind = |exe: &Option<String>, kind: Option<&str>| exe.is_none() && kind != Some("msi");
    if blind(&tool.exe_path, tool.kind) || tool.copies.iter().any(|c| blind(&c.exe_path, c.kind)) {
        return Err("De installer kan niet zien of deze tool openstaat. Verwijder hem via Instellingen > Apps.".into());
    }
    let exes: Vec<String> = std::iter::once(&tool.exe_path).chain(tool.copies.iter().map(|c| &c.exe_path)).flatten().cloned().collect();
    let _pause = crate::ai::pause(&query.id, &exes);
    if exes.iter().any(|exe| is_running(exe)) {
        return Err("Sluit de tool eerst, zodat er geen werk verloren gaat.".into());
    }
    #[cfg(target_os = "linux")]
    return crate::linux::uninstall(&query.id);
    #[cfg(not(target_os = "linux"))]
    {
        let commands = std::iter::once(&tool.uninstall).chain(tool.copies.iter().map(|c| &c.uninstall));
        for command in commands {
            let command = command.as_deref().ok_or("Windows weet niet hoe deze tool te verwijderen is; doe het via Instellingen > Apps.")?;
            let (program, args) = legacy_command(command)?;
            let code = process::run_and_wait(&program, &args)?;
            let kind = if program.to_ascii_lowercase().contains("msiexec") { "msi" } else { "nsis" };
            setup_result(kind, code)?;
            // Een NSIS-uninstaller gaat verder in een kopie van zichzelf en is dan
            // al terug voordat hij klaar is. Klaar is hij als het register leeg is.
            let left = |c: &str| {
                crate::registry::scan(std::slice::from_ref(query))
                    .iter()
                    .flat_map(|t| std::iter::once(t.uninstall.clone()).chain(t.copies.iter().map(|x| x.uninstall.clone())))
                    .flatten()
                    .any(|u| u == c)
            };
            let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
            while left(command) {
                if std::time::Instant::now() > until {
                    return Err("De uninstaller is niet klaar gekomen; kijk bij Instellingen > Apps.".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
        Ok(())
    }
}

/// Draait er een proces vanaf dit programma?
pub fn is_running(exe: &str) -> bool {
    process::is_running(exe)
}

/// Verwijder een installatie stil met haar UninstallString uit het register.
/// NSIS: `/S`; MSI: `/X{…} /passive /norestart`; Inno Setup: `/VERYSILENT`.
fn remove_legacy(uninstall_string: &str) -> Result<u32, String> {
    let (program, args) = legacy_command(uninstall_string)?;
    process::run_and_wait(&program, &args)
}

/// Bouw de stille verwijderopdracht uit een UninstallString uit het register:
/// programma plus argumenten als aparte waarden (nooit via een shell-string).
/// NSIS: `/S`; MSI: `/X{…} /passive /norestart`; Inno Setup: `/VERYSILENT`.
fn legacy_command(uninstall_string: &str) -> Result<(String, Vec<String>), String> {
    let (program, args) = split_command(uninstall_string);
    let mut args = split_args(&args);
    let lower = program.to_ascii_lowercase();
    if lower.ends_with("msiexec.exe") || lower.ends_with("msiexec") {
        for a in args.iter_mut() {
            if a.get(..2).is_some_and(|head| head.eq_ignore_ascii_case("/i")) {
                a.replace_range(..2, "/X");
            }
        }
        args.push("/passive".into());
        args.push("/norestart".into());
    } else if lower.contains("unins") && lower.ends_with(".exe") && !lower.ends_with("uninstall.exe") {
        args.push("/VERYSILENT".into());
        args.push("/SUPPRESSMSGBOXES".into());
        args.push("/NORESTART".into());
    } else {
        args.push("/S".into());
    }
    Ok((program, args))
}

/// Splits een opdrachtregel uit het register in programma en argumenten; het
/// programma staat vaak tussen aanhalingstekens.
fn split_command(command: &str) -> (String, String) {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].to_string(), rest[end + 1..].trim().to_string());
        }
    }
    match c.split_once(' ') {
        Some((p, a)) => (p.to_string(), a.trim().to_string()),
        None => (c.to_string(), String::new()),
    }
}

/// Splits een argumentenstring in aparte argumenten; dubbele aanhalingstekens
/// groeperen (zoals CommandLineToArgvW).
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Arguments als één parameters-reeks voor de shell-fallback (alleen bij
/// elevatie): paden met spaties tussen aanhalingstekens.
#[cfg(windows)]
fn quote_join(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() {
                "\"\"".to_string()
            } else if a.chars().any(|c| c.is_whitespace() || c == '"') {
                format!("\"{}\"", a.replace('"', "\"\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Stop het wachten op het sluiten van een tool (knop "Annuleren").
pub fn cancel(id: &str) {
    let mut set = CANCELLED.lock().unwrap_or_else(|e| e.into_inner());
    if !set.iter().any(|c| c == id) {
        set.push(id.to_string());
    }
}

static CANCELLED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn clear_cancel(id: &str) -> bool {
    let mut set = CANCELLED.lock().unwrap_or_else(|e| e.into_inner());
    let before = set.len();
    set.retain(|c| c != id);
    set.len() != before
}

fn wait_until_closed(id: &str, exe: &str) -> Result<(), String> {
    while process::is_running(exe) {
        if clear_cancel(id) {
            return Err("Bijwerken geannuleerd; de tool is niet gewijzigd.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    Ok(())
}

/// Pad van msiexec (uit SYSTEMROOT, dus geen afhankelijkheid van PATH).
#[cfg(windows)]
fn msiexec_path() -> String {
    std::env::var("SYSTEMROOT")
        .map(|r| format!(r"{r}\System32\msiexec.exe"))
        .unwrap_or_else(|_| "msiexec.exe".into())
}

/// Programma en argumenten voor een stille update, als aparte waarden (nooit
/// via een shell-string).
///
/// NSIS (Tauri): `/S` stil, `/UPDATE` updatemodus (geen WebView2-installatie,
/// app-gegevens en autostart blijven staan); zonder `/R`, want het opnieuw
/// starten doet de installer zelf. MSI: `/passive` toont alleen een
/// voortgangsbalk, `/norestart` laat het herstarten van Windows aan de gebruiker.
/// Inno Setup: `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`, met `/CURRENTUSER` of
/// `/ALLUSERS` zodat de update in dezelfde modus en map landt als de installatie.
fn silent_command(kind: &str, setup: &std::path::Path) -> Result<(String, Vec<String>), String> {
    let ext = setup
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let exe = || setup.to_string_lossy().into_owned();
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    match (kind, ext.as_str()) {
        ("nsis" | "nsisUser", "exe") => Ok((exe(), args(&["/S", "/UPDATE"]))),
        ("innoUser", "exe") => Ok((exe(), args(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER"]))),
        ("inno", "exe") => Ok((exe(), args(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/ALLUSERS"]))),
        ("msi", "msi") => {
            #[cfg(windows)]
            let msiexec = msiexec_path();
            #[cfg(not(windows))]
            let msiexec = "msiexec.exe".to_string();
            let path = setup.to_string_lossy().into_owned();
            Ok((msiexec, args(&["/i", path.as_str(), "/passive", "/norestart"])))
        }
        _ => Err(format!("De setup ({}) past niet bij deze installatie ({kind}).", setup.display())),
    }
}

/// Exitcode van de setup naar een oordeel; `Ok(true)` als Windows opnieuw moet
/// opstarten om het af te ronden.
fn setup_result(kind: &str, code: u32) -> Result<bool, String> {
    match (kind, code) {
        (_, 0) => Ok(false),
        ("msi", 3010) | ("msi", 1641) => Ok(true),
        ("msi", 1602) | ("nsis" | "nsisUser", 1) | ("inno" | "innoUser", 2 | 5) => Err("De setup is geannuleerd.".into()),
        ("msi", 1618) => Err("Er loopt al een andere installatie; probeer het straks opnieuw.".into()),
        (_, code) => Err(format!("De setup stopte met code {code}.")),
    }
}

/// Haal de setup uit een `.nsis.zip`: precies één `.exe` in de hoofdmap.
#[cfg(windows)]
fn unpack_setup(
    zip_path: &std::path::Path,
    dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("uitpakken: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("uitpakken: {e}"))?;
    let names = archive
        .file_names()
        .map(|n| n.map(|n| n.into_owned()))
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| format!("uitpakken: {e}"))?;
    let setups: Vec<String> = names
        .into_iter()
        .filter(|n| n.to_ascii_lowercase().ends_with(".exe"))
        .collect();
    let [name] = setups.as_slice() else {
        return Err("uitpakken: verwacht precies één setup in het zip-bestand".into());
    };
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("uitpakken: ongeldige bestandsnaam in het zip-bestand".into());
    }
    let out = dir.join(name);
    let mut entry = archive.by_name(name).map_err(|e| format!("uitpakken: {e}"))?;
    let mut dest = std::fs::File::create(&out).map_err(|e| format!("uitpakken: {e}"))?;
    std::io::copy(&mut entry, &mut dest).map_err(|e| format!("uitpakken: {e}"))?;
    Ok(out)
}

#[cfg(not(windows))]
fn unpack_setup(
    _zip_path: &std::path::Path,
    _dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    Err("Een .nsis.zip is alleen voor Windows.".into())
}

#[cfg(windows)]
fn run_installer(
    id: &str,
    _display_name: Option<&str>,
    path: &std::path::Path,
) -> Result<&'static str, String> {
    let is_msi = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);
    if id == "openaec-installer" && !is_msi && installed_per_user() {
        // Zelf bijwerken (stap 6 van OpenAEC-Blueprint#33): de setup stil, in
        // dezelfde per-gebruiker-installatie (geen UAC). De Tauri-setup sluit de
        // draaiende installer, installeert en start hem met `/R` opnieuw; de
        // frontend sluit de installer meteen na deze aanroep.
        std::process::Command::new(path)
            .args(SELF_UPDATE_ARGS)
            .spawn()
            .map_err(|e| format!("setup starten: {e}"))?;
        return Ok("selfUpdating");
    }
    if is_msi {
        // msiexec regelt zelf de elevatie voor een perMachine-installatie.
        spawn_with_elevation(&msiexec_path(), &[format!("/i"), path.to_string_lossy().into_owned()])?;
    } else {
        spawn_with_elevation(&path.to_string_lossy(), &[])?;
    }
    Ok("ranInstaller")
}

/// Start een programma direct via CreateProcess (geen shell ertussen). Alleen
/// als dat met "os error 740" (ERROR_ELEVATION_REQUIRED) faalt — de setup
/// vereist beheerdersrechten — vallen we terug op de Windows-shell
/// (ShellExecuteW), die het UAC-venster toont volgens het manifest van de exe.
#[cfg(windows)]
fn spawn_with_elevation(program: &str, args: &[String]) -> Result<(), String> {
    match std::process::Command::new(program).args(args).spawn() {
        Ok(_child) => Ok(()),
        Err(e) if e.raw_os_error() == Some(740) => {
            let params = quote_join(args);
            shell_execute(program, if params.is_empty() { None } else { Some(&params) })
        }
        Err(e) => Err(format!("starten: {e}")),
    }
}

/// De vlaggen van de Tauri-NSIS-setup voor zelf bijwerken: stil, als update, en
/// daarna de installer opnieuw starten.
#[cfg(windows)]
const SELF_UPDATE_ARGS: [&str; 3] = ["/S", "/UPDATE", "/R"];

/// Staat de installer per gebruiker geïnstalleerd (onder `%LOCALAPPDATA%`, zoals
/// de NSIS-setup met `installMode: currentUser`)? Alleen dan werkt hij zichzelf
/// stil bij; een systeembrede of MSI-installatie doorloopt de gewone setup.
#[cfg(windows)]
fn installed_per_user() -> bool {
    let (Ok(exe), Some(local)) = (std::env::current_exe(), std::env::var_os("LOCALAPPDATA")) else {
        return false;
    };
    exe.starts_with(std::path::Path::new(&local))
}

/// Start een bestand via de Windows-shell (ShellExecuteW). Met een leeg werkwoord
/// gebruikt Windows de standaardactie ("open") en wordt het programma zo nodig
/// geëleveerd volgens zijn manifest.
#[cfg(windows)]
fn shell_execute(file: &str, params: Option<&str>) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    let file_w = wide(file);
    let params_w = params.map(wide);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),                                     // geen ouder-venster
            std::ptr::null(),                                        // standaardwerkwoord ("open")
            file_w.as_ptr(),
            params_w.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            std::ptr::null(),                                        // standaard-werkmap
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW geeft een pseudo-HINSTANCE > 32 terug bij succes.
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        // 1223 = ERROR_CANCELLED (UAC geweigerd), 5 = SE_ERR_ACCESSDENIED.
        let msg = match code {
            5 | 1223 => "installatie geannuleerd (geen beheerdersrechten gegeven)".to_string(),
            other => format!("installer starten (code {other})"),
        };
        Err(msg)
    }
}

#[cfg(target_os = "linux")]
fn run_installer(
    id: &str,
    display_name: Option<&str>,
    path: &std::path::Path,
) -> Result<&'static str, String> {
    let is_appimage = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("appimage"))
        .unwrap_or(false);
    if !is_appimage {
        return Err("Geen ondersteund installatiebestand voor Linux (AppImage verwacht).".into());
    }
    if id == "openaec-installer" {
        // Zelf-update: vervang de draaiende AppImage; herstart daarna.
        crate::linux::self_update(path)?;
        Ok("selfReplaced")
    } else {
        crate::linux::install_appimage(id, display_name.unwrap_or(id), path)?;
        Ok("installed")
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn run_installer(
    _id: &str,
    _display_name: Option<&str>,
    _path: &std::path::Path,
) -> Result<&'static str, String> {
    Err("Installeren wordt op dit platform nog niet ondersteund.".into())
}

/// Start een geïnstalleerde tool.
#[cfg(windows)]
pub fn launch(exe_path: &str) -> Result<(), String> {
    let path = std::path::Path::new(exe_path);
    if !path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("exe"))
        .unwrap_or(false)
        || !path.exists()
    {
        return Err("Programma niet gevonden.".into());
    }
    let mut cmd = std::process::Command::new(path);
    if let Some(parent) = path.parent() {
        cmd.current_dir(parent);
    }
    // Los van de installer: een app die op de uitvoer van een gesloten programma
    // schrijft, kan daarop vastlopen.
    let null = std::process::Stdio::null;
    cmd.stdin(null()).stdout(null()).stderr(null());
    cmd.spawn().map_err(|e| format!("starten: {e}"))?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn launch(exe_path: &str) -> Result<(), String> {
    crate::linux::launch(exe_path)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn launch(_exe_path: &str) -> Result<(), String> {
    Err("Starten wordt op dit platform nog niet ondersteund.".into())
}

/// Processen: draait een tool nog, en een setup starten en op het einde wachten.
#[cfg(windows)]
mod process {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, INFINITE,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn from_wide(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    /// Draait er een proces vanaf precies dit exe-bestand? Eerst op naam, dan
    /// op het volledige pad. Is het pad niet op te vragen (een proces met
    /// meer rechten), dan telt de naam: liever te lang wachten dan een tool
    /// met open werk laten afsluiten.
    pub fn is_running(exe: &str) -> bool {
        let path = std::path::Path::new(exe);
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
            return false;
        };
        let wanted = exe.to_lowercase();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            let mut ok = Process32FirstW(snapshot, &mut entry) != 0;
            while ok && !found {
                if from_wide(&entry.szExeFile).to_lowercase() == name {
                    found = match full_path(entry.th32ProcessID) {
                        Some(p) => p.to_lowercase() == wanted,
                        None => true,
                    };
                }
                ok = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
            found
        }
    }

    fn full_path(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(handle);
            ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// Start `file` met `args` en wacht tot het proces klaar is. Eerst direct
    /// via CreateProcess (geen shell); pas bij "os error 740"
    /// (ERROR_ELEVATION_REQUIRED) via de Windows-shell (ShellExecuteExW), die
    /// het UAC-venster toont volgens het manifest van de setup.
    pub fn run_and_wait(file: &str, args: &[String]) -> Result<u32, String> {
        match std::process::Command::new(file).args(args).spawn() {
            Ok(mut child) => {
                let status = child.wait().map_err(|e| format!("wachten: {e}"))?;
                return Ok(status.code().map(|c| c as u32).unwrap_or(u32::MAX));
            }
            Err(e) if e.raw_os_error() == Some(740) => {}
            Err(e) => return Err(format!("setup starten: {e}")),
        }
        let params = super::quote_join(args);
        let file_w = wide(file);
        let params_w = wide(&params);
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS;
            info.lpFile = file_w.as_ptr();
            info.lpParameters = if params.is_empty() { std::ptr::null() } else { params_w.as_ptr() };
            info.nShow = SW_SHOWNORMAL;
            if ShellExecuteExW(&mut info) == 0 {
                return Err(match GetLastError() {
                    // ERROR_CANCELLED: de UAC-vraag is geweigerd.
                    1223 => "geannuleerd (geen beheerdersrechten gegeven)".to_string(),
                    code => format!("setup starten (code {code})"),
                });
            }
            if info.hProcess.is_null() {
                return Err("setup starten: geen proces".into());
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 0u32;
            let ok = GetExitCodeProcess(info.hProcess, &mut code) != 0;
            CloseHandle(info.hProcess);
            if ok {
                Ok(code)
            } else {
                Err("setup: geen exitcode".into())
            }
        }
    }
}

#[cfg(not(windows))]
mod process {
    #[cfg(target_os = "linux")]
    pub use crate::linux::is_running;

    #[cfg(not(target_os = "linux"))]
    pub fn is_running(_exe: &str) -> bool {
        false
    }

    pub fn run_and_wait(_file: &str, _args: &[String]) -> Result<u32, String> {
        Err("Stil bijwerken kan alleen op Windows.".into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(dir: &std::path::Path, entries: &[(&str, &[u8])]) -> std::path::PathBuf {
        let path = dir.join("test.nsis.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("openaec-installer-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unpacks_the_single_setup() {
        let dir = temp_dir("ok");
        let zip = zip_with(&dir, &[("Open Planner Studio_2026.43.0_x64-setup.exe", b"MZ setup")]);
        let out = unpack_setup(&zip, &dir).unwrap();
        assert_eq!(out.file_name().unwrap(), "Open Planner Studio_2026.43.0_x64-setup.exe");
        assert_eq!(std::fs::read(&out).unwrap(), b"MZ setup");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_zero_two_or_nested_setups() {
        let dir = temp_dir("bad");
        let none = zip_with(&dir, &[("readme.txt", b"x")]);
        assert!(unpack_setup(&none, &dir).is_err());
        let two = zip_with(&dir, &[("a-setup.exe", b"a"), ("b-setup.exe", b"b")]);
        assert!(unpack_setup(&two, &dir).is_err());
        let nested = zip_with(&dir, &[("../evil-setup.exe", b"x")]);
        assert!(unpack_setup(&nested, &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;

    #[test]
    fn silent_arguments_follow_the_kind_of_setup() {
        let exe = std::path::Path::new(r"C:\Temp\Open Planner Studio_2026.43.0_x64-setup.exe");
        let msi = std::path::Path::new(r"C:\Temp\App_1.0.0_x64_en-US.msi");
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(silent_command("nsis", exe).unwrap().1, v(&["/S", "/UPDATE"]));
        assert_eq!(silent_command("nsisUser", exe).unwrap().1, v(&["/S", "/UPDATE"]));
        assert_eq!(
            silent_command("innoUser", exe).unwrap().1,
            v(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER"])
        );
        assert_eq!(
            silent_command("inno", exe).unwrap().1,
            v(&["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/ALLUSERS"])
        );
        assert!(silent_command("inno", msi).is_err());
        let (prog, args) = silent_command("msi", msi).unwrap();
        assert!(prog.to_ascii_lowercase().ends_with("msiexec.exe"));
        // Het pad van de MSI gaat als aparte argumentenwaarde mee, niet als
        // shell-string met aanhalingstekens.
        assert_eq!(args, v(&["/i", r"C:\Temp\App_1.0.0_x64_en-US.msi", "/passive", "/norestart"]));
        // Een MSI-installatie nooit met een NSIS-setup bijwerken, en andersom.
        assert!(silent_command("msi", exe).is_err());
        assert!(silent_command("nsis", msi).is_err());
    }

    #[test]
    fn exit_codes_become_a_verdict() {
        assert_eq!(setup_result("nsis", 0), Ok(false));
        assert_eq!(setup_result("msi", 3010), Ok(true));
        assert!(setup_result("nsis", 1).unwrap_err().contains("geannuleerd"));
        assert!(setup_result("msi", 1602).unwrap_err().contains("geannuleerd"));
        assert!(setup_result("msi", 1603).unwrap_err().contains("1603"));
    }

    #[test]
    fn cancel_is_used_once() {
        cancel("test-tool");
        assert!(clear_cancel("test-tool"));
        assert!(!clear_cancel("test-tool"));
    }

    #[test]
    fn only_the_own_repo_releases_are_allowed() {
        assert!(url_allowed(
            "OpenAEC-Foundation/open-planner-studio",
            "https://github.com/OpenAEC-Foundation/open-planner-studio/releases/download/v2026.47.0/Open.Planner.Studio_2026.47.0_x64-setup.exe"
        ));
        assert!(url_allowed(
            "OpenAEC-Foundation/open-planner-studio",
            "https://github.com/OpenAEC-Foundation/open-planner-studio/releases/latest/download/latest.json"
        ));
        // Een andere repository, ook onder github.com, is niet toegestaan.
        assert!(!url_allowed(
            "OpenAEC-Foundation/open-planner-studio",
            "https://github.com/evil/other/releases/download/v1/x.exe"
        ));
        // Geen github.com, geen releases-pad, geen http.
        assert!(!url_allowed("a/b", "https://example.com/a/b/releases/download/v1/x.exe"));
        assert!(!url_allowed("a/b", "https://github.com/a/b/raw/main/x.exe"));
        assert!(!url_allowed("a/b", "http://github.com/a/b/releases/download/v1/x.exe"));
        assert!(!url_allowed("a/b", "https://github.com/a/b"));
    }

    #[test]
    fn arguments_are_split_like_a_command_line() {
        assert_eq!(split_args(r#"/I{GUID} /passive"#), vec!["/I{GUID}", "/passive"]);
        assert_eq!(
            split_args(r#""C:\Program Files\App\unins000.exe" /VERYSILENT"#),
            vec![r"C:\Program Files\App\unins000.exe", "/VERYSILENT"]
        );
        assert_eq!(split_args("  "), Vec::<String>::new());
        assert_eq!(split_args(r#"a "b c" d"#), vec!["a", "b c", "d"]);
    }

    #[test]
    fn legacy_uninstall_becomes_silent_arguments() {
        // MSI: /I… wordt /X…, plus /passive /norestart.
        let (prog, args) = legacy_command(r#"MsiExec.exe /I{B839249A-32F4-404D-A4E8-D9D35E9E9E48}"#).unwrap();
        assert_eq!(prog, "MsiExec.exe");
        assert_eq!(args, vec!["/X{B839249A-32F4-404D-A4E8-D9D35E9E9E48}", "/passive", "/norestart"]);
        // NSIS-uninstaller: /S erachter.
        let (prog, args) = legacy_command(r#""C:\Users\nino\AppData\Local\Open Planner Studio\uninstall.exe""#).unwrap();
        assert!(prog.ends_with("uninstall.exe"));
        assert_eq!(args, vec!["/S"]);
        // Inno Setup: /VERYSILENT erachter.
        let (prog, args) = legacy_command(r#""C:\Program Files\App\unins000.exe" /SILENT"#).unwrap();
        assert!(prog.ends_with("unins000.exe"));
        assert_eq!(args, vec!["/SILENT", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
    }

    #[cfg(windows)]
    #[test]
    fn arguments_are_quoted_for_the_shell_fallback() {
        assert_eq!(quote_join(&["/S".into()]), "/S");
        assert_eq!(
            quote_join(&["/i".into(), r"C:\Temp\App 1.0_x64_en-US.msi".into()]),
            r#"/i "C:\Temp\App 1.0_x64_en-US.msi""#
        );
    }
}

#[cfg(all(test, windows))]
mod process_tests {
    #[test]
    fn sees_a_running_exe_by_its_full_path() {
        let me = std::env::current_exe().unwrap();
        assert!(super::process::is_running(&me.to_string_lossy()));
        // Zelfde bestandsnaam, andere map: geen treffer.
        let elsewhere = std::env::temp_dir().join(me.file_name().unwrap());
        assert!(!super::process::is_running(&elsewhere.to_string_lossy()));
    }
}
