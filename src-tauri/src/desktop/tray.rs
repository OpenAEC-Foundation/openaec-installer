//! Het icoon in de tray. Staat het er, dan verbergt sluiten alleen het venster.

use super::texts::{count, text};
use super::Desktop;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const ID: &str = "openaec";

/// Wat er nu moet staan: niets, of een icoon met deze teksten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub language: String,
    pub updates: usize,
}

pub fn show(app: &AppHandle, wanted: Option<Wanted>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // Zonder de bibliotheek voor de tray geeft Linux geen fout maar een panic.
        let placed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &wanted {
            Some(wanted) => place(&handle, wanted).is_ok(),
            None => {
                handle.remove_tray_by_id(ID);
                false
            }
        }))
        .unwrap_or(false);
        let desktop = handle.state::<Arc<Desktop>>();
        desktop.in_tray.store(placed, Ordering::Relaxed);
        desktop.tray_missing.store(wanted.is_some() && !placed, Ordering::Relaxed);
        desktop.repaint();
    });
}

fn place(app: &AppHandle, Wanted { language, updates }: &Wanted) -> tauri::Result<()> {
    let status = if *updates == 0 { text(language, "tray.current") } else { count(language, "tray.updates", *updates) };
    let status = format!("OpenAEC Installer: {status}");
    let item = |id: &str, key: &str| MenuItem::with_id(app, id, text(language, key), true, None::<&str>);
    let menu = Menu::with_items(app, &[&item("open", "tray.open")?, &item("check", "home.check")?, &item("quit", "tray.quit")?])?;
    if let Some(tray) = app.tray_by_id(ID) {
        tray.set_menu(Some(menu))?;
        return tray.set_tooltip(Some(status));
    }
    // Een eigen tekening: het logo zelf heeft te dunne lijnen voor deze maat.
    let icon = tauri::include_image!("icons/tray.png");
    TrayIconBuilder::with_id(ID).icon(icon).menu(&menu).show_menu_on_left_click(false).tooltip(status).on_menu_event(|app, event| match event.id.as_ref() {
        "open" => super::show(app),
        "check" => {
            super::show(app);
            app.state::<Arc<Desktop>>().spawn(|desktop| desktop.launcher.check_now());
        }
        "quit" => app.state::<Arc<Desktop>>().leave(),
        _ => {}
    })
    .on_tray_icon_event(|tray, event| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            super::show(tray.app_handle());
        }
    })
    .build(app)
    .map(drop)
}
