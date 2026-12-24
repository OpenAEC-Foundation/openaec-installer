//! Naast wat Tauri nodig heeft: wat de kern en het scherm delen, uit dezelfde bestanden.
//!
//! - `logos.rs`: het pictogram van elke app, voor haar snelkoppeling in het menu van Linux.
//! - `texts.rs`: de teksten per taal. Elke map in `locales` is een taal.

use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("de map van het project");
    let watch = |path: &str| {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
        root.join(path)
    };

    watch("public/logos");
    let catalog = std::fs::read(watch("src/data/catalog.json")).expect("de catalogus is te lezen");
    let catalog: serde_json::Value = serde_json::from_slice(&catalog).expect("de catalogus is geldige JSON");
    let logos = catalog["apps"].as_array().expect("de apps").iter().filter_map(|app| {
        let file = root.join("public").join(app["logo"].as_str()?.trim_start_matches('/'));
        let extension = file.extension()?.to_str()?;
        Some(format!("({:?}, {extension:?}, include_bytes!({file:?}))", app["id"].as_str()?))
    });
    write("logos.rs", logos);

    let mut languages: Vec<PathBuf> = std::fs::read_dir(watch("src/i18n/locales")).expect("de talen").flatten().map(|entry| entry.path()).collect();
    languages.sort();
    write("texts.rs", languages.iter().map(|folder| format!("({:?}, include_str!({:?}))", folder.file_name().expect("een taalcode").to_string_lossy(), folder.join("common.json"))));

    tauri_build::build()
}

fn write(name: &str, items: impl Iterator<Item = String>) {
    let folder = std::env::var("OUT_DIR").expect("OUT_DIR");
    let list = format!("&[{}]", items.collect::<Vec<_>>().join(",\n"));
    std::fs::write(Path::new(&folder).join(name), list).expect("te schrijven");
}
