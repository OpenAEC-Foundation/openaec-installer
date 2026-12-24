//! De paar teksten buiten het venster: bij het icoon in de tray, in meldingen en in de
//! vensters om een bestand te kiezen. Ze komen uit dezelfde vertalingen als het scherm.

use serde_json::Value;
use std::sync::LazyLock;

static TEXTS: LazyLock<[(&str, Value); 2]> = LazyLock::new(|| {
    let read = |text: &str| serde_json::from_str(text).expect("de vertaling is geldige JSON; een test bewaakt dat");
    [("nl", read(include_str!("../../../src/i18n/locales/nl/common.json"))), ("en", read(include_str!("../../../src/i18n/locales/en/common.json")))]
});

/// De tekst met deze sleutel, zoals `tray.open`.
pub fn text(language: &str, key: &str) -> String {
    let texts = TEXTS.iter().find(|(code, _)| *code == language).unwrap_or(&TEXTS[0]);
    texts.1.pointer(&format!("/{}", key.replace('.', "/"))).and_then(Value::as_str).unwrap_or(key).into()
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
        for (language, _) in TEXTS.iter() {
            for key in ["tray.open", "tray.quit", "tray.current", "home.check", "webFiles.open", "webFiles.save"] {
                assert_ne!(text(language, key), key, "{language}");
            }
            for key in ["tray.updates", "tray.ready"] {
                assert!(count(language, key, 1) != count(language, key, 2) && count(language, key, 2).contains('2'), "{language} {key}");
            }
        }
    }
}
