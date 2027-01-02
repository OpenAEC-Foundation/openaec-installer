//! Wat de launcher bewaart, en wat de apps van hem lezen.
//!
//! - `settings.json`: wat de gebruiker koos.
//! - `releases.json`: de nieuwste versies van de laatste controle.
//! - `updates.json`: voor de apps zelf (OpenAEC-Blueprint, docs/updates). Een app die daar
//!   met haar eigen programma bij staat, en waarvan de controle hooguit een dag oud is,
//!   laat het bijwerken aan de launcher over. Anders werkt ze zichzelf bij.
//! - `look.json`: ook voor de apps, het thema, de tekstgrootte en de taal. Een app neemt ze
//!   over, tenzij de gebruiker in die app zelf iets anders koos.

use super::State;
use crate::{folders, locks};
use crate::release::Release;
use crate::version::older;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Werk apps vanzelf bij zodra ze dicht zijn.
    pub automatic: bool,
    /// Geef een melding als er een update is.
    pub notify: bool,
    /// Blijf na het sluiten van het venster in de tray.
    pub tray: bool,
    #[serde(flatten)]
    pub look: Look,
}

/// Hoe alle apps eruitzien.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    /// Een van `THEMES`.
    pub theme: String,
    /// Een van `TEXT_SIZES`.
    pub text_size: String,
    /// Een taalcode, of `auto` voor die van de computer.
    pub language: String,
}

/// De thema's van de huisstijl (`openaec-tokens.css`).
pub const THEMES: [&str; 5] = ["light", "dark", "blueprint", "high-contrast-light", "high-contrast-dark"];
pub const TEXT_SIZES: [&str; 3] = ["compact", "standard", "large"];

impl Default for Look {
    fn default() -> Self {
        Self { theme: "light".into(), text_size: "standard".into(), language: "auto".into() }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { automatic: false, notify: true, tray: false, look: Look::default() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Versions {
    /// De laatste ronde die iets opleverde, in seconden sinds 1970.
    pub checked_at: Option<u64>,
    /// De versie van de launcher die toen keek. Een andere kiest soms een ander bestand uit
    /// dezelfde release.
    pub checked_by: String,
    pub apps: BTreeMap<String, Known>,
    /// Per app de versie waarvan de gebruiker al een melding kreeg.
    pub told: BTreeMap<String, String>,
    /// Per app de versie die niet te vertrouwen was. Die biedt de launcher niet meer aan.
    pub refused: BTreeMap<String, Refused>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    pub version: String,
    /// In seconden sinds 1970. Het kan aan het netwerk of de klok gelegen hebben, dus de
    /// weigering geldt een dag, of tot iemand op Controleren klikt.
    pub at: u64,
}

impl Versions {
    pub fn refuses(&self, id: &str) -> bool {
        self.refused.get(id).is_some_and(|refused| self.apps.get(id).is_some_and(|known| known.release.version == refused.version))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    pub release: Release,
    /// Wanneer deze versie echt van GitHub kwam. Een mislukte controle maakt haar niet
    /// weer vers.
    pub checked_at: u64,
}

/// De map met deze bestanden; `None` in een test zonder schijf.
#[derive(Debug, Clone)]
pub struct Store(pub Option<PathBuf>);

impl Store {
    /// `None`: er is niets, of het is niet te lezen.
    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&std::fs::read(self.0.as_ref()?.join(name)).ok()?).ok()
    }

    /// Wijzig wat er in een bestand staat. Een andere launcher, zoals die op de
    /// opdrachtregel, kan er intussen in geschreven hebben: `value` begint dus bij wat er
    /// nu staat.
    pub fn update<T: Serialize + DeserializeOwned>(&self, name: &str, value: &mut T, change: impl FnOnce(&mut T)) {
        let _one = self.0.as_ref().map(|_| locks::wait("store"));
        if let Some(now) = self.read(name) {
            *value = now;
        }
        change(value);
        self.write(name, value);
    }

    /// Lukt bewaren niet, dan werkt de launcher door en vraagt hij het de volgende keer
    /// opnieuw.
    fn write(&self, name: &str, value: &impl Serialize) {
        if let (Some(folder), Ok(text)) = (&self.0, serde_json::to_vec_pretty(value)) {
            let _ = folders::write(&folder.join(name), &text);
        }
    }

    /// Alleen als er iets anders in komt te staan: een app die openstaat, let hierop.
    pub fn write_look(&self, look: &Look) {
        let new = json!({ "version": 1, "theme": look.theme, "textSize": look.text_size, "language": look.language });
        if self.read::<Value>("look.json").as_ref() != Some(&new) {
            self.write("look.json", &new);
        }
    }

    /// Alleen als er iets anders in komt te staan: apps lezen dit bij elke start.
    pub fn write_updates(&self, state: &State, launcher: Option<&Path>, now: u64) {
        let apps = for_apps(state);
        let before: Value = self.read("updates.json").unwrap_or_default();
        if before["apps"] != apps || before["installer"] != json!(launcher) {
            self.write("updates.json", &json!({ "version": 2, "checked": rfc3339(now), "installer": launcher, "apps": apps }));
        }
    }
}

/// Alleen de installaties waar een passende setup voor is. Een andere, zoals een
/// draagbare versie, werkt zichzelf bij.
fn for_apps(state: &State) -> Value {
    let mut apps = serde_json::Map::new();
    for (id, installations) in state.installed.iter().flatten() {
        let Some(known) = state.versions.apps.get(id).filter(|_| !state.versions.refuses(id)) else { continue };
        let copies: Vec<_> = installations.iter().filter(|i| known.release.matching(i.setup, i.scope).is_some()).filter_map(|i| i.program.as_ref()).collect();
        if copies.is_empty() {
            continue;
        }
        let mut app = json!({ "latest": known.release.version, "checked_at": known.checked_at, "copies": copies });
        if let Some(page) = &known.release.page_url {
            app["page_url"] = json!(page);
        }
        apps.insert(id.clone(), app);
    }
    Value::Object(apps)
}

/// Welke updates de gebruiker nog niet weet: (id, versie).
pub fn untold(ready: Vec<(String, String)>, told: &BTreeMap<String, String>) -> Vec<(String, String)> {
    ready.into_iter().filter(|(id, version)| told.get(id).is_none_or(|t| older(t, version))).collect()
}

/// `2026-10-29T18:00:00Z`.
fn rfc3339(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Van dagen sinds 1970 naar een datum (Howard Hinnant).
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}Z", doy - (153 * mp + 2) / 5 + 1, rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_utc_times() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_793_286_000), "2026-10-29T15:00:00Z");
        assert_eq!(rfc3339(1_835_308_799), "2028-02-27T23:59:59Z");
    }

    #[test]
    fn tells_a_version_once() {
        let ready = |v: &str| vec![("a".to_string(), v.to_string())];
        let told = BTreeMap::from([("a".to_string(), "2026.10.0".to_string())]);
        assert_eq!(untold(ready("2026.9.0"), &told), []);
        assert_eq!(untold(ready("2026.10.0"), &told), []);
        assert_eq!(untold(ready("2026.11.0"), &told).len(), 1);
    }
}
