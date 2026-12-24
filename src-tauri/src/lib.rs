mod ai;
mod authenticode;
mod background;
mod github;
mod heatloss;
mod huisstijl;
mod installer;
mod launch;
#[cfg(target_os = "linux")]
mod linux;
mod manifest;
mod registry;
mod signature;

/// Scan op geïnstalleerde OpenAEC-tools (Windows-register / Linux-appmap).
#[tauri::command]
fn get_installed_tools(queries: Vec<registry::ToolQuery>) -> Vec<registry::InstalledTool> {
    registry::scan(&queries)
}

/// Haal parallel de laatste GitHub-release op voor elke repo.
#[tauri::command]
async fn get_latest_releases(repos: Vec<github::RepoRef>) -> Vec<github::ReleaseInfo> {
    github::fetch_all(repos).await
}

/// Download een installer-asset naar de app-map en installeer hem op de manier
/// die bij het platform past (Windows: setup starten; Linux: AppImage plaatsen).
/// Met `pubkey` moet `signature` kloppen, anders wordt er niets geïnstalleerd;
/// op Windows moet het `.exe`/`.msi` ook een geldige Authenticode-handtekening
/// hebben (zie `authenticode.rs`).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn download_and_run_installer(
    app: tauri::AppHandle,
    id: String,
    repo: String,
    url: String,
    file_name: String,
    display_name: Option<String>,
    signature: Option<String>,
    pubkey: Option<String>,
    allow_unsigned: bool,
) -> Result<installer::InstallOutcome, String> {
    installer::download_and_run(app, id, repo, url, file_name, display_name, signature, pubkey, allow_unsigned).await
}

/// Werk een geïnstalleerde tool stil bij met dezelfde soort setup (`kind`),
/// na het sluiten door de gebruiker, en start hem daarna opnieuw als hij
/// openstond. Fasen gaan als `update-phase`-events naar de frontend.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn update_tool(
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
    when: installer::When,
) -> Result<installer::UpdateOutcome, String> {
    installer::update(app, id, repo, url, file_name, display_name, signature, pubkey, allow_unsigned, kind, exe_path, legacy_uninstall, when).await
}

/// Stop het wachten tot een tool gesloten is.
#[tauri::command]
fn cancel_update(id: String) {
    installer::cancel(&id)
}

/// Start een geïnstalleerde tool.
#[tauri::command]
fn launch_tool(exe_path: String) -> Result<(), String> {
    installer::launch(&exe_path)
}

/// Verwijder een geïnstalleerde tool.
#[tauri::command]
async fn uninstall_tool(query: registry::ToolQuery) -> Result<(), String> {
    installer::uninstall(query).await
}

/// De opdracht waarmee de installer gestart is (`--update <id>`, `--check`), of
/// een opdracht die een tweede start heeft doorgegeven.
#[tauri::command]
fn take_launch_request() -> Option<launch::LaunchRequest> {
    launch::take()
}

/// Schrijf het statusbestand dat de apps lezen (`updates.json`).
#[tauri::command]
fn write_update_status(apps: std::collections::BTreeMap<String, launch::AppStatus>) -> Result<String, String> {
    launch::write_status(&apps).map(|p| p.display().to_string())
}

/// Sluit de installer, na `--check`.
#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

/// Start de installer opnieuw, nadat hij zijn eigen AppImage heeft vervangen.
#[tauri::command]
fn restart(app: tauri::AppHandle) {
    launch::restart(&app)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Zo start een AI-programma de installer: zonder venster, als MCP-server.
    if std::env::args().nth(1).as_deref() == Some(ai::ARGUMENT) {
        return ai::serve();
    }
    let request = launch::LaunchRequest::from_args(std::env::args());
    if !launch::claim_single_instance(&request) {
        return;
    }
    launch::set_startup(request);
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(heatloss::Targets::default())
        .setup(|app| {
            background::watch(app.handle().clone());
            Ok(())
        })
        .on_window_event(background::keep_running)
        .invoke_handler(tauri::generate_handler![
            heatloss::heatloss_open,
            heatloss::heatloss_save,
            get_installed_tools,
            get_latest_releases,
            download_and_run_installer,
            update_tool,
            cancel_update,
            launch_tool,
            uninstall_tool,
            ai::ai_status,
            ai::ai_enable,
            ai::ai_allow_app,
            ai::ai_connect,
            take_launch_request,
            write_update_status,
            quit,
            restart,
            background::tray,
            background::notify,
            huisstijl::huisstijl_example,
            huisstijl::huisstijl_load,
            huisstijl::huisstijl_check,
            huisstijl::huisstijl_from_yaml,
            huisstijl::huisstijl_file,
            huisstijl::huisstijl_save,
            huisstijl::huisstijl_overview,
            huisstijl::huisstijl_use,
            huisstijl::huisstijl_clear,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
