//! Alle apps die de launcher kent, uit `src/data/catalog.json`. Dat ene bestand
//! lezen ook het scherm (`src/data/catalog.ts`) en het releasebestand
//! (`scripts/build-feed.mjs`). De volgorde erin is die op volwassenheid.
//!
//! De kern kiest zelf van welke repository hij downloadt en welke sleutel daarbij
//! hoort. Het scherm, een script of een AI geeft alleen de id van een app door.

use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct App {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// "eigenaar/naam" op GitHub.
    pub repo: Option<String>,
    /// Begin van de naam van de setup, voor een release met de setups van meerdere apps.
    pub asset_prefix: Option<String>,
    /// Zo begon die naam eerst. Telt alleen als de release er geen met de nieuwe naam heeft.
    pub old_asset_prefix: Option<String>,
    /// De naam in het register van Windows, als die anders is dan `name`.
    pub registry_name: Option<String>,
    /// Eerdere namen in het register. Bijwerken zet zo'n installatie om naar de nieuwe naam.
    pub old_names: Vec<String>,
    /// Het programma, voor als het register niet zegt waar het staat.
    pub exe_name: Option<String>,
    /// Zo heette het programma eerst.
    pub old_exe_name: Option<String>,
    /// De sleutel waarmee de app haar releases ondertekent (`plugins.updater.pubkey`).
    pub pubkey: Option<String>,
    /// Setups zonder handtekening van Windows mogen, omdat de maker ze niet ondertekent.
    pub allow_unsigned: bool,
    /// Tijdelijk nergens te zien.
    pub hidden: bool,
    pub commands: Option<Standard>,
    /// Een webtool die bestanden op de computer opent en bewaart (`desktop/web_files.rs`).
    pub files: Option<Files>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Desktop,
    Web,
}

/// De app houdt zich vanaf versie `since` aan de afspraak voor opdrachten.
#[derive(Debug, Clone, Deserialize)]
pub struct Standard {
    pub key: String,
    /// Het programma voor de opdrachtregel. Zonder dit volgt de app alleen de keuzes op de
    /// AI-pagina, en staat in `ai/apps.rs` hoe ze te bereiken is.
    pub cli: Option<String>,
    pub since: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Files {
    /// Wat de webtool opent en bewaart; een nieuw project krijgt de eerste.
    pub formats: Vec<Format>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Format {
    pub extension: String,
    /// Deze tekst staat in elk bestand van deze webtool. Zonder dit is het bestand van alle
    /// tools samen, zoals `.ifcx`.
    pub mark: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    launcher: App,
    apps: Vec<App>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| serde_json::from_str(include_str!("../../src/data/catalog.json")).expect("catalog.json klopt; een test bewaakt dat"));

impl App {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn in_registry(&self) -> &str {
        self.registry_name.as_deref().unwrap_or(&self.name)
    }
}

/// De apps om te installeren, op volwassenheid.
pub fn apps() -> impl Iterator<Item = &'static App> {
    CATALOG.apps.iter().filter(|a| a.kind == Kind::Desktop && !a.hidden)
}

pub fn app(id: &str) -> Option<&'static App> {
    apps().find(|a| a.id == id)
}

/// Een webtool die bij bestanden op de computer mag.
pub fn with_files(id: &str) -> Option<&'static App> {
    CATALOG.apps.iter().find(|a| a.id == id && !a.hidden && a.files.is_some())
}

/// De launcher zelf: geen app in het overzicht, wel met een eigen release.
pub fn launcher() -> &'static App {
    &CATALOG.launcher
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_can_be_fetched_and_found() {
        let ids: std::collections::HashSet<_> = CATALOG.apps.iter().map(|a| &a.id).collect();
        assert_eq!(ids.len(), CATALOG.apps.len());
        for app in apps().chain([launcher()]) {
            let repo = app.repo.as_deref().unwrap_or_else(|| panic!("{} heeft geen repo", app.id));
            assert_eq!(repo.split('/').filter(|p| !p.is_empty()).count(), 2, "{repo}");
            // De id is ook een mapnaam.
            assert!(app.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{}", app.id);
        }
        assert!(with_files("open-heatloss-studio").is_some() && with_files("open-planner-studio").is_none());
    }
}
