//! Wat de installer doet zonder dat iemand kijkt: aan blijven in de tray, op tijd
//! naar updates kijken en het melden als er een klaarstaat.
//!
//! De regels zelf (wat is nieuw, wat mag vanzelf) staan in de frontend, bij de
//! rest van het bijwerken (`src/lib/useTools.ts`). Hier staat alleen wat het
//! systeem moet doen. De klok loopt hier, want een webview die niet te zien is,
//! zet haar eigen timers bijna stil.

use crate::launch;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Window, WindowEvent};

const TRAY: &str = "openaec";
/// Zo vaak krijgt de frontend de kans om te controleren en bij te werken; in een
/// ontwikkelbuild vaker, zodat het te proberen is.
const TICK: Duration = Duration::from_secs(if cfg!(debug_assertions) { 10 } else { 10 * 60 });

/// Staat het icoon in de tray? Dan verbergt sluiten het venster.
static IN_TRAY: AtomicBool = AtomicBool::new(false);

/// Geef opdrachten van een tweede start door en laat de klok tikken. De tijd is
/// die van de computer, zodat ook de uren in slaapstand meetellen.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = SystemTime::now();
        loop {
            std::thread::sleep(Duration::from_millis(500));
            // Blijft komen tot de frontend de opdracht ophaalt.
            if launch::waiting() {
                let _ = app.emit("launch-request", ());
            }
            if last.elapsed().map_or(true, |passed| passed >= TICK) {
                last = SystemTime::now();
                let _ = app.emit("tick", ());
            }
        }
    });
}

pub fn keep_running(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if IN_TRAY.load(Ordering::Relaxed) {
            api.prevent_close();
            let _ = window.hide();
        }
    }
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[derive(serde::Deserialize)]
pub struct Labels {
    open: String,
    check: String,
    quit: String,
    /// Wat er bij het icoon staat, zoals "2 updates".
    status: String,
}

/// Zet het icoon in de tray, met deze teksten, of haal het weg. Geeft terug of het
/// er staat: niet elk Linux-systeem heeft een tray.
#[tauri::command]
pub async fn tray(app: AppHandle, labels: Option<Labels>) -> bool {
    let (done, result) = std::sync::mpsc::channel();
    let handle = app.clone();
    let asked = app.run_on_main_thread(move || {
        // Zonder de tray-bibliotheek van Linux geeft het maken geen fout maar een panic.
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match labels {
            Some(labels) => place(&handle, &labels).is_ok(),
            None => {
                handle.remove_tray_by_id(TRAY);
                false
            }
        }));
        let _ = done.send(made.unwrap_or(false));
    });
    let present = asked.is_ok() && tauri::async_runtime::spawn_blocking(move || result.recv().unwrap_or(false)).await.unwrap_or(false);
    IN_TRAY.store(present, Ordering::Relaxed);
    present
}

fn place(app: &AppHandle, labels: &Labels) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", &labels.open)?, &item("check", &labels.check)?, &item("quit", &labels.quit)?])?;
    if let Some(tray) = app.tray_by_id(TRAY) {
        tray.set_menu(Some(menu))?;
        return tray.set_tooltip(Some(&labels.status));
    }
    let mut builder = TrayIconBuilder::with_id(TRAY).menu(&menu).show_menu_on_left_click(false).tooltip(&labels.status);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "check" => {
                show(app);
                let _ = app.emit("check-now", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Een melding van het systeem. Lukt dat niet, dan staat het nog in de installer.
#[tauri::command]
pub fn notify(app: AppHandle, title: String, body: String) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
}
