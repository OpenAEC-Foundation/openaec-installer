//! De launcher als programma met een venster. Hier staat alleen wat daarbij hoort: het
//! scherm vertellen dat er iets veranderde, het icoon in de tray, meldingen, en af en toe
//! kijken of er iets nieuws is. Wat de launcher doet, staat in `launcher`.

mod huisstijl;
mod texts;
mod tray;
mod web_files;

use crate::commands::{self, Session};
use crate::launcher::{Launcher, Next, Snapshot, Who};
use crate::problem::Problem;
use crate::start::{self, Request};
use crate::{ai, download, folders, system};
use openaec_command::link;
use serde::Serialize;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, Window, WindowEvent};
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
    /// Er staat een huisstijl op het scherm die nog niet bewaard is.
    unsaved: AtomicBool,
    /// Het venster is gesloten; de launcher stopt zodra zijn werk klaar is.
    leaving: AtomicBool,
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
            let session = Arc::new(Session { launcher: launcher.clone(), who: Who::Nobody, window: Some(Arc::new(Main(app.clone()))) });
            let answer = move |request: link::Request| {
                let result = session.run(&request.command, &request.params).map_err(|problem| problem.to_string());
                request.answer(result);
            };
            let server = link::Server::start(&folder, env!("CARGO_PKG_VERSION"), answer).ok()?;
            // De launcher heeft geen document, dus er raakt ook niets kwijt als hij sluit.
            let _ = server.front(&link::Front::default());
            Some(server)
        });
        let desktop = Arc::new(Self { app, launcher, changed, language: Mutex::new("en".into()), in_tray: AtomicBool::new(false), tray_missing: AtomicBool::new(false), unsaved: AtomicBool::new(false), leaving: AtomicBool::new(false), _link: link });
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

    /// De gebruiker wil weg. Eerst wat niet verloren mag gaan: een huisstijl die nog niet
    /// bewaard is, en een app die net bijgewerkt wordt of daarop wacht.
    fn leave(&self) {
        if self.unsaved.load(Ordering::Relaxed) {
            show(&self.app);
            let _ = self.app.emit("unsaved", ());
        } else if self.launcher.working() {
            if let Some(window) = self.app.get_webview_window("main") {
                let _ = window.hide();
            }
            if !self.leaving.swap(true, Ordering::Relaxed) {
                let language = self.language();
                let waiting = self.launcher.waiting_for();
                let text = if waiting.is_empty() { texts::text(&language, "tray.finishingText") } else { texts::text(&language, "tray.finishingWaiting").replace("{{names}}", &waiting.join(", ")) };
                let _ = self.app.notification().builder().title(texts::text(&language, "tray.finishing")).body(text).show();
            }
        } else {
            self.app.exit(0);
        }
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
            if request.ai {
                let _ = desktop.app.emit("ai", ());
            }
            if let Some(id) = request.update {
                desktop.update(id);
            }
        });
        self.spawn(|desktop| {
            desktop.launcher.open();
            let mut last = SystemTime::now();
            loop {
                if desktop.leaving.load(Ordering::Relaxed) {
                    if !desktop.launcher.working() {
                        desktop.app.exit(0);
                    }
                } else if last.elapsed().map_or(true, |passed| passed >= TICK) {
                    last = SystemTime::now();
                    desktop.launcher.tick();
                    desktop.tell();
                }
                std::thread::sleep(POLL);
            }
        });
    }
}

struct Main(AppHandle);

impl commands::Window for Main {
    fn may_close(&self, who: Who) -> Result<(), Problem> {
        // Een script of een AI sluit geen venster waar iemand naar kijkt.
        if who == Who::Nobody && self.0.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(true)) {
            return Err(Problem::WindowOpen);
        }
        let unsaved = self.0.try_state::<Arc<Desktop>>().is_some_and(|d| d.unsaved.load(Ordering::Relaxed));
        if unsaved { Err(Problem::Unsaved) } else { Ok(()) }
    }

    fn finish(&self, next: Next) {
        match next {
            Next::Quit => self.0.exit(0),
            Next::Restart => {
                start::release();
                // Niet `request_restart`: die geeft de nieuwe de omgeving van de oude AppImage mee.
                if let Err(problem) = folders::own_program().and_then(|own| system::start_with(&own, &[])) {
                    eprintln!("{problem}");
                }
                self.0.exit(0);
            }
        }
    }
}

fn show(app: &AppHandle) {
    if let Some(desktop) = app.try_state::<Arc<Desktop>>() {
        desktop.leaving.store(false, Ordering::Relaxed);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Past het venster niet op het scherm, zoals op een laptop met grote letters, dan wordt
/// het zo groot als kan.
fn fit(window: &WebviewWindow) {
    let (Ok(Some(monitor)), Ok(size), Ok(inner)) = (window.current_monitor(), window.outer_size(), window.inner_size()) else { return };
    let space = monitor.work_area();
    // Op Linux is het scherm soms nog niet bekend; dan is de ruimte nul.
    let known = space.size.width > 0 && space.size.height > 0;
    if known && (size.width > space.size.width || size.height > space.size.height) {
        let fitting = PhysicalSize::new(size.width.min(space.size.width), size.height.min(space.size.height));
        let middle = |start: i32, space: u32, size: u32| start + (space - size) as i32 / 2;
        // `set_size` gaat over het venster zonder rand.
        let border = PhysicalSize::new(size.width.saturating_sub(inner.width), size.height.saturating_sub(inner.height));
        let _ = window.set_size(PhysicalSize::new(fitting.width.saturating_sub(border.width), fitting.height.saturating_sub(border.height)));
        let _ = window.set_position(PhysicalPosition::new(middle(space.position.x, space.size.width, fitting.width), middle(space.position.y, space.size.height, fitting.height)));
    }
}

fn on_window(window: &Window, event: &WindowEvent) {
    let Some(desktop) = window.try_state::<Arc<Desktop>>() else { return };
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if desktop.in_tray.load(Ordering::Relaxed) {
                let _ = window.hide();
            } else {
                desktop.leave();
            }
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
    let session = Session { launcher: desktop.launcher.clone(), who: Who::Person, window: Some(Arc::new(Main(desktop.app.clone()))) };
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

/// Er staat iets in het venster, dus het kan open. Naar voren, ook als een ander programma
/// de launcher startte: een agent die toestemming vraagt, moet je zien.
#[tauri::command]
fn show_window(app: AppHandle) {
    show(&app);
}

/// Het scherm zegt of er een huisstijl op staat die nog niet bewaard is.
#[tauri::command]
fn set_unsaved(desktop: State<Arc<Desktop>>, unsaved: bool) {
    desktop.unsaved.store(unsaved, Ordering::Relaxed);
}

/// De gebruiker laat die huisstijl toch los.
#[tauri::command]
fn discard_and_leave(desktop: State<Arc<Desktop>>) {
    desktop.unsaved.store(false, Ordering::Relaxed);
    desktop.leave();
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
            ai::start();
            #[cfg(target_os = "linux")]
            if let Ok(own) = crate::folders::own_program() {
                crate::installed::linux::show_own(&own);
            }
            if let Some(window) = app.get_webview_window("main") {
                fit(&window);
            }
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
            show_window,
            set_language,
            set_unsaved,
            discard_and_leave,
            web_files::web_file_open,
            web_files::web_file_save,
            ai::ai_status,
            ai::ai_enable,
            ai::ai_allow_app,
            ai::ai_work,
            ai::ai_connect,
            ai::ai_answer,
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
        .build(tauri::generate_context!())
        .expect("het venster van de launcher start")
        .run(|_, _event| {
            #[cfg(target_os = "linux")]
            if matches!(_event, tauri::RunEvent::Exit) {
                system::stop_window_programs();
            }
        });
}
