//! Updates for Tauri apps (OpenAEC-Blueprint#33): an app updates itself, and
//! leaves it to the OpenAEC Installer (the launcher) when that keeps this copy up
//! to date.
//!
//! In the app:
//!
//! ```ignore
//! tauri::Builder::default()
//!     .plugin(openaec_update::init("open-planner-studio"))
//! ```
//!
//! with `"openaec-update:default"` in the capabilities, and in the frontend:
//!
//! ```js
//! const { via, update } = await invoke("plugin:openaec-update|check");
//! if (via === "own") {
//!   // The app's own updater, as without the launcher.
//! } else if (update) {
//!   // Show the notice. After a click and the close plan (save or discard changes):
//!   await invoke("plugin:openaec-update|update_now"); // closes the app
//! }
//! ```
//!
//! The plugin never starts the launcher by itself; only `update_now` does. The
//! launcher opens the app again after the update.
//!
//! The contract in `update_core.rs` is the same file as
//! `openaec_ui::design::update` in OpenAEC-Blueprint, copied by
//! `scripts/sync-openaec.mjs`; change it there.

#[allow(dead_code)]
mod update_core;
pub use update_core::*;

#[cfg(feature = "tauri")]
mod plugin;
#[cfg(feature = "tauri")]
pub use plugin::init;
