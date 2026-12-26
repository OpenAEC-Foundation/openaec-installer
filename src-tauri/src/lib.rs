//! De launcher van OpenAEC: apps installeren, bijwerken en openen, voor mensen, scripts en
//! AI.
//!
//! - `launcher`: de kern. Alles wat de launcher weet en doet.
//! - `commands`: die kern als lijst met opdrachten.
//! - `desktop`: het programma met een venster.
//! - `cli`: hetzelfde zonder venster, en de MCP-server van de launcher zelf.
//! - `ai`: één verbinding waarmee een AI bij alle apps kan.
//!
//! Daaronder: `catalog` (welke apps er zijn), `release` (de nieuwste versies), `download`,
//! `signature` en `authenticode` (alleen starten wat te vertrouwen is), `setup` (stil
//! installeren), `installed` (wat er staat) en `system` (programma's op deze computer).

mod ai;
mod authenticode;
mod catalog;
mod cli;
mod commands;
mod desktop;
mod download;
mod folders;
mod installed;
mod launcher;
mod locks;
mod problem;
mod release;
mod setup;
mod signature;
mod start;
mod system;
mod version;

pub use cli::run as cli;

pub fn run() {
    system::keep_pipes_private();
    let mut args = std::env::args().skip(1).peekable();
    match args.peek().map(String::as_str) {
        // Zo start een AI-programma de ene verbinding met alle apps.
        Some(ai::ARGUMENT) => return ai::serve(),
        // De opdrachtregel. In een AppImage is er geen ander programma om te starten.
        Some("--cli") => std::process::exit(cli::run(args.skip(1))),
        _ => {}
    }
    let request = start::Request::read(args);
    if request.check {
        return launcher::Launcher::new(|| {}).check_now();
    }
    if start::claim(&request) {
        desktop::run(request);
    }
}
