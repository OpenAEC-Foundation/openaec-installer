//! De launcher als programma met een venster. Hier staat alleen wat daarbij hoort: het
//! scherm vertellen dat er iets veranderde, het icoon in de tray, meldingen, en af en toe
//! kijken of er iets nieuws is. Wat de launcher doet, staat in `launcher`.

mod huisstijl;
mod texts;
mod tray;
mod web_files;

use crate::commands::Session;
use crate::launcher::{Launcher, Next, Snapshot, Who};
use crate::problem::Problem;
use crate::start::{self, Request};
use crate::{ai, download};
use openaec_command::link;
use serde::Serialize;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State, Window, WindowEvent};
use tauri_plugin_notification::NotificationExt;

/// Zo vaak kijkt de launcher of er iets te doen is; in een ontwikkelbuild vaker, zodat
/// het te proberen is.
const TICK: Duration = Duration::from_secs(if cfg!(debug_assertions) { 10 } else { 10 * 60 });
const POLL: Duration = Duration::from_millis(500);

pub struct Desktop {
    app: AppHandle,
    launcher: Arc<Launcher>,
    changed: Sender<()>,
    language: Mutex<String>,
    in_tray: AtomicBool,
    /// Dit Linux heeft geen tray.
    tray_missing: AtomicBool,
    /// Zo komt een programma op deze computer bij de open launcher.
    _link: Option<link::Server>,
}

/// Wat het scherm toont.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Screen {
    #[serde(flatten)]
    snapshot: Snapshot,
    tray_missing: bool,
}

impl Desktop {
    fn new(app: AppHandle) -> Arc<Self> {
        let (changed, changes) = channel();
        let tell = changed.clone();
        let launcher = Arc::new(Launcher::new(move || {
            let _ = tell.send(());
        }));
        let link = openaec_command::settings_dir("launcher").and_then(|folder| {
            let session = Arc::new(Session { launcher: launcher.clone(), who: Who::Nobody, finish: Some(finish(&app)) });
            let answer = move |request: link::Request| {
                let result = session.run(&request.command, &request.params).map_err(|problem| problem.to_string());
                request.answer(result);
            };
            link::Server::start(&folder, env!("CARGO_PKG_VERSION"), answer).ok()
        });
        let desktop = Arc::new(Self { app, launcher, changed, language: Mutex::new("nl".into()), in_tray: AtomicBool::new(false), tray_missing: AtomicBool::new(false), _link: link });
        let painter = desktop.clone();
        std::thread::spawn(move || {
            let mut tray = None;
            while changes.recv().is_ok() {
                // Wat kort na elkaar verandert, is één keer tekenen.
                std::thread::sleep(Duration::from_millis(20));
                while changes.try_recv().is_ok() {}
                let screen = painter.screen();
                let wanted = screen.snapshot.settings.tray.then(|| tray::Wanted { language: painter.language(), updates: screen.snapshot.updates() });
                let _ = painter.app.emit("changed", screen);
                if tray != wanted {
                    tray::show(&painter.app, wanted.clone());
                    tray = wanted;
                }
            }
        });
        desktop
    }

    fn screen(&self) -> Screen {
        Screen { snapshot: self.launcher.snapshot(), tray_missing: self.tray_missing.load(Ordering::Relaxed) }
    }

    fn repaint(&self) {
        let _ = self.changed.send(());
    }

    fn language(&self) -> String {
        self.language.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn spawn(self: &Arc<Self>, act: impl FnOnce(&Self) + Send + 'static) {
        let desktop = self.clone();
        std::thread::spawn(move || act(&desktop));
    }

    /// Een app vroeg om bijgewerkt te worden. Hoe het afloopt, staat op haar kaart.
    fn update(self: &Arc<Self>, id: String) {
        self.spawn(move |desktop| drop(desktop.launcher.update(&id, Who::FromApp)));
    }

    /// Meld nieuwe updates, als niemand naar het venster kijkt.
    fn tell(&self) {
        if self.app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true)) {
            return;
        }
        let news = self.launcher.news();
        if !news.is_empty() {
            let title = texts::count(&self.language(), "tray.ready", news.len());
            let body = news.iter().map(|(name, version)| format!("{name} {version}")).collect::<Vec<_>>().join(", ");
            let _ = self.app.notification().builder().title(title).body(body).show();
        }
    }

    /// Luister naar een tweede start, en kijk af en toe of er iets nieuws is. De tijd is
    /// die van de computer, zodat ook de uren in slaapstand meetellen.
    fn watch(self: &Arc<Self>) {
        let desktop = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(POLL);
            let Some(request) = start::next() else { continue };
            if request.check {
                desktop.spawn(|d| d.launcher.check_now());
                continue;
            }
            show(&desktop.app);
            if let Some(id) = request.update {
                desktop.update(id);
            }
        });
        self.spawn(|desktop| {
            desktop.launcher.open();
            let mut last = SystemTime::now();
            loop {
                if last.elapsed().map_or(true, |passed| passed >= TICK) {
                    last = SystemTime::now();
                    desktop.launcher.tick();
                    desktop.tell();
                }
                std::thread::sleep(POLL);
            }
        });
    }
}

/// Na het bijwerken van de launcher zelf.
fn finish(app: &AppHandle) -> Arc<dyn Fn(Next) + Send + Sync> {
    let app = app.clone();
    Arc::new(move |next| match next {
        Next::Quit => app.exit(0),
        Next::Restart => {
            start::release();
            app.request_restart();
        }
    })
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn on_window(window: &Window, event: &WindowEvent) {
    let Some(desktop) = window.try_state::<Arc<Desktop>>() else { return };
    match event {
        WindowEvent::CloseRequested { api, .. } if desktop.in_tray.load(Ordering::Relaxed) => {
            api.prevent_close();
            let _ = window.hide();
        }
        // Iemand kan intussen zelf iets geïnstalleerd of verwijderd hebben.
        WindowEvent::Focused(true) => desktop.spawn(|d| d.launcher.scan()),
        _ => {}
    }
}

#[tauri::command]
fn state(desktop: State<Arc<Desktop>>) -> Screen {
    desktop.screen()
}

/// Voer een opdracht uit, zoals de opdrachtregel en een AI dat ook doen.
#[tauri::command]
async fn run_command(desktop: State<'_, Arc<Desktop>>, id: String, params: Value) -> Result<Value, Problem> {
    let session = Session { launcher: desktop.launcher.clone(), who: Who::Person, finish: Some(finish(&desktop.app)) };
    tauri::async_runtime::spawn_blocking(move || session.run(&id, &params)).await.unwrap_or_else(|e| Err(Problem::failed("command", e)))
}

#[tauri::command]
fn dismiss(desktop: State<Arc<Desktop>>, id: String) {
    desktop.launcher.dismiss(&id);
}

/// De taal van het scherm, voor de tray en de meldingen.
#[tauri::command]
fn set_language(desktop: State<Arc<Desktop>>, language: String) {
    *desktop.language.lock().unwrap_or_else(|e| e.into_inner()) = language;
    desktop.repaint();
}

pub fn run(request: Request) {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(web_files::Files::default())
        .setup(move |app| {
            download::clean();
            let desktop = Desktop::new(app.handle().clone());
            app.manage(desktop.clone());
            desktop.watch();
            if let Some(id) = request.update {
                desktop.update(id);
            }
            Ok(())
        })
        .on_window_event(on_window)
        .invoke_handler(tauri::generate_handler![
            state,
            run_command,
            dismiss,
            set_language,
            web_files::web_file_open,
            web_files::web_file_save,
            ai::ai_status,
            ai::ai_enable,
            ai::ai_allow_app,
            ai::ai_connect,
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
        .expect("het venster van de launcher start");
}
