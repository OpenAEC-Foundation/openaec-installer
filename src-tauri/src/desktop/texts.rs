//! De paar teksten buiten het venster: bij het icoon in de tray, in meldingen en in de
//! vensters om een bestand te kiezen. Ze komen uit dezelfde vertalingen als het scherm.

use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Per taal wat er in `common.json` staat, uit `build.rs`.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/texts.rs"));

static TEXTS: LazyLock<BTreeMap<&str, Value>> = LazyLock::new(|| {
    let read = |text: &str| serde_json::from_str(text).expect("de vertaling is geldige JSON; een test bewaakt dat");
    FILES.iter().map(|(language, text)| (*language, read(text))).collect()
});

/// De tekst met deze sleutel, zoals `tray.open`; staat hij er niet in deze taal, dan in het Engels.
pub fn text(language: &str, key: &str) -> String {
    let place = format!("/{}", key.replace('.', "/"));
    let find = |language: &str| TEXTS.get(language)?.pointer(&place)?.as_str();
    find(language).or_else(|| find("en")).unwrap_or(key).into()
}

/// Een tekst met een aantal erin.
pub fn count(language: &str, key: &str, count: usize) -> String {
    text(language, &format!("{key}_{}", if count == 1 { "one" } else { "other" })).replace("{{count}}", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_there_in_every_language() {
        assert_eq!(text("xx", "tray.quit"), text("en", "tray.quit"));
        for language in TEXTS.keys() {
            for key in ["tray.open", "tray.quit", "tray.current", "tray.finishing", "tray.finishingText", "tray.finishingWaiting", "home.check", "webFiles.open", "webFiles.save"] {
                assert_ne!(text(language, key), key, "{language}");
            }
            for key in ["tray.updates", "tray.ready"] {
                assert!(count(language, key, 1) != count(language, key, 2) && count(language, key, 2).contains('2'), "{language} {key}");
            }
        }
    }
}
