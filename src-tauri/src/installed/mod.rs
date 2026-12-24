//! Welke apps er op deze computer staan. Een app kan er vaker op staan, bijvoorbeeld
//! voor één gebruiker en voor iedereen; elke installatie telt mee.

use crate::setup::{Scope, Setup};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
mod appimage;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
mod menu;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installation {
    pub version: Option<String>,
    pub program: Option<PathBuf>,
    pub scope: Scope,
    /// Met wat voor setup de app erop kwam. Bijwerken gaat met dezelfde soort, anders
    /// staat de app er daarna twee keer op.
    pub setup: Setup,
    /// De app staat er nog onder deze eerdere naam op.
    pub old_name: Option<String>,
    /// De opdracht in het register van Windows om de app te verwijderen.
    #[serde(skip)]
    pub uninstall: Option<String>,
}

/// Per app (id) elke installatie.
pub type Installed = BTreeMap<String, Vec<Installation>>;

pub fn scan() -> Installed {
    #[cfg(windows)]
    return windows::scan();
    #[cfg(target_os = "linux")]
    return linux::scan();
    #[cfg(not(any(windows, target_os = "linux")))]
    Installed::new()
}
