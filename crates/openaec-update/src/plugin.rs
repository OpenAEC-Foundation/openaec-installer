//! The Tauri plugin: `check` says who updates this copy of the app, and
//! `update_now` hands the update to the launcher.
use crate::{check_installed, hand_over, Route};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime, State};

/// The app's catalogue id in the installer, such as `open-planner-studio`.
struct AppId(&'static str);

/// The plugin for the app with catalogue id `app_id`, the id in the
/// installer's catalogue (`src/data/catalog.json`).
pub fn init<R: Runtime>(app_id: &'static str) -> TauriPlugin<R> {
    Builder::<R>::new("openaec-update")
        .invoke_handler(tauri::generate_handler![check, update_now])
        .setup(move |app, _api| {
            app.manage(AppId(app_id));
            Ok(())
        })
        .build()
}

fn route<R: Runtime>(app: &AppHandle<R>, id: &AppId) -> Route {
    check_installed(id.0, &app.package_info().version.to_string())
}

/// `{ via: "launcher", update: { latest, current, … } | null }`, or
/// `{ via: "own" }`: then the app's own updater looks.
#[tauri::command]
fn check<R: Runtime>(app: AppHandle<R>, id: State<'_, AppId>) -> Route {
    route(&app, &id)
}

/// Hands the update to the launcher and closes the app. Call it after the app's
/// close plan. After an error the app stays open.
#[tauri::command]
fn update_now<R: Runtime>(app: AppHandle<R>, id: State<'_, AppId>) -> Result<(), String> {
    let Route::Launcher { update: Some(update) } = route(&app, &id) else {
        return Err("The OpenAEC Installer has no update for this app.".into());
    };
    hand_over(&update)?;
    app.exit(0);
    Ok(())
}
