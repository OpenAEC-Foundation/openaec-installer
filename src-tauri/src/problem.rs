//! Wat er mis kan gaan, als code met gegevens. Het scherm maakt er een zin van in de
//! taal van de gebruiker (`problem.*` in de vertalingen); de opdrachtregel en een AI
//! krijgen de Engelse tekst van hier.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum Problem {
    /// GitHub is niet te bereiken.
    Offline,
    /// GitHub gaf een foutcode.
    Github { status: u16 },
    /// Te veel vragen vanaf dit netwerk; `until` in seconden sinds 1970.
    RateLimited { until: Option<u64> },
    NoReleases,
    /// De release heeft niets voor dit systeem.
    NothingForSystem,
    /// De release heeft geen setup van de soort waarmee de app geïnstalleerd is.
    NoMatchingSetup,
    /// De app kwam er niet met de launcher op.
    NotOurs,
    /// Niet ondertekend, of de handtekening klopt niet: er is niets gestart.
    NotSigned,
    BadSignature { detail: String },
    Cancelled,
    /// Er loopt al iets met deze app.
    Busy,
    /// Er loopt al een andere installatie op deze computer.
    OtherSetup,
    NoPermission,
    /// Hiervoor vraagt Windows een beheerder, en er kijkt niemand mee.
    NeedsAdmin,
    SetupFailed { exit: u32 },
    /// Het verwijderen stopte: Windows kreeg geen toestemming, of er ging iets mis.
    NotRemoved { exit: u32 },
    NotInstalled,
    /// Het programma staat er niet meer.
    ProgramGone,
    /// De app stopte met een fout zodra ze open was.
    StoppedAtOnce,
    /// De app staat open.
    Open,
    /// Het venster van de launcher staat open, en een script of een AI sluit dat niet.
    WindowOpen,
    /// De app draait zonder venster en heeft werk dat ze nergens kwijt kan.
    UnsavedInBackground,
    /// Niet te zien of de app openstaat.
    CannotTell,
    /// De uninstaller is nog niet klaar.
    StillRemoving,
    /// Deze launcher is door iets anders geïnstalleerd en kan zichzelf niet bijwerken.
    ManagedElsewhere,
    UnknownApp { id: String },
    /// De huisstijl op het scherm is nog niet bewaard.
    Unsaved,
    /// De gebruiker wil niet dat deze AI de apps gebruikt.
    NotAllowed,
    /// De gebruiker heeft nog niet geantwoord.
    NotAnswered,
    /// Een bestand van de launcher of van een AI-programma.
    Unreadable { path: String, detail: String },
    Unwritable { path: String, detail: String },
    /// De instellingen van een AI-programma zijn stuk; er is niets aan gewijzigd.
    BrokenSettings { path: String },
    /// Daar staat al een eigen regel met onze naam.
    OwnEntry { path: String },
    Failed { detail: String },
}

impl Problem {
    pub fn failed(what: &str, detail: impl fmt::Display) -> Self {
        Self::Failed { detail: format!("{what}: {detail}") }
    }

    pub fn unreadable(path: &Path, detail: impl fmt::Display) -> Self {
        Self::Unreadable { path: path.display().to_string(), detail: detail.to_string() }
    }

    pub fn unwritable(path: &Path, detail: impl fmt::Display) -> Self {
        Self::Unwritable { path: path.display().to_string(), detail: detail.to_string() }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline => write!(f, "GitHub cannot be reached. Check the internet connection."),
            Self::Github { status } => write!(f, "GitHub answered with error {status}."),
            Self::RateLimited { .. } => write!(f, "GitHub does not give versions for now: this network asked too often. It works again within the hour."),
            Self::NoReleases => write!(f, "This app has no release yet."),
            Self::NothingForSystem => write!(f, "The latest release has nothing for this system."),
            Self::NoMatchingSetup => write!(f, "The latest release has no setup of the kind this app was installed with."),
            Self::NotOurs => write!(f, "This app was not installed by the launcher. Update or remove it where it came from."),
            Self::NotSigned => write!(f, "The download is not signed. Nothing was started."),
            Self::BadSignature { detail } => write!(f, "The signature of the download is wrong ({detail}). Nothing was started."),
            Self::Cancelled => write!(f, "Cancelled. Nothing was changed."),
            Self::Busy => write!(f, "This app is already being installed, updated or removed."),
            Self::OtherSetup => write!(f, "Another installation is running on this computer. Try again when it is done."),
            Self::NoPermission => write!(f, "Windows got no permission for this, so it did not go on."),
            Self::NeedsAdmin => write!(f, "Windows asks an administrator before it updates this app, so it was skipped. Update it on its own, or let the user do it in the OpenAEC Installer."),
            Self::SetupFailed { exit } => write!(f, "The setup stopped with code {exit}."),
            Self::NotRemoved { exit } => write!(f, "The app was not removed (code {exit}). If the person answered No when Windows asked for permission, try again and let them answer Yes."),
            Self::NotInstalled => write!(f, "This app is not installed."),
            Self::ProgramGone => write!(f, "The program of this app was not found."),
            Self::StoppedAtOnce => write!(f, "This app started, and stopped again right away with an error. Ask the person to open it themselves. If that fails too, installing it again may help."),
            Self::Open => write!(f, "This app is open. Ask the person to save their work and close it."),
            Self::WindowOpen => write!(f, "The window of the OpenAEC Installer is open, and only the person closes that. Ask them to update it with the button in that window, or to close the window and run this again."),
            Self::UnsavedInBackground => write!(f, "This app works in the background and has work it could not save, so nothing was changed. Ask the person to open the app, save that work and close it."),
            Self::CannotTell => write!(f, "It is not clear whether this app is open, so nothing was changed. Use the settings of Windows."),
            Self::StillRemoving => write!(f, "The uninstaller did not finish. Look in the settings of Windows."),
            Self::ManagedElsewhere => write!(f, "This launcher was installed in another way and is updated there."),
            Self::UnknownApp { id } => write!(f, "There is no app {id}. apps.list gives them all."),
            Self::Unsaved => write!(f, "The house style in the launcher has changes that are not saved."),
            Self::NotAllowed => write!(f, "The user does not want this AI to use their apps. They can change that on the AI page of the OpenAEC Installer."),
            Self::NotAnswered => write!(f, "The user has not answered yet. The OpenAEC Installer is asking them; run this again when they have allowed it."),
            Self::Unreadable { path, detail } => write!(f, "{path} cannot be read ({detail})."),
            Self::Unwritable { path, detail } => write!(f, "{path} cannot be written ({detail})."),
            Self::BrokenSettings { path } => write!(f, "{path} is not valid JSON. Nothing in it was changed."),
            Self::OwnEntry { path } => write!(f, "{path} already has its own entry with this name. Nothing in it was changed."),
            Self::Failed { detail } => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for Problem {}

impl From<Problem> for String {
    fn from(problem: Problem) -> Self {
        problem.to_string()
    }
}
