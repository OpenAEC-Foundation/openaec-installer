//! Authenticode-controle van een gedownload installatiebestand, vóórdat het
//! wordt gestart.
//!
//! Waarom: een virusscanner (o.a. Microsoft Defender, `Trojan:Win32/Suschil!rfn`)
//! ziet een programma dat een exe downloadt en start als een downloader. Daarom
//! controleert de installer elk gedownload `.exe`/`.msi` op een geldige
//! Authenticode-handtekening (WinVerifyTrust) en start het alleen als die klopt.
//! Een bestand zonder handtekening mag alleen door als de minisign-controle met
//! de publieke sleutel van de tool uit de catalogus (`pubkey`) klopt, of als de
//! catalogus de tool expliciet als `allowUnsigned` markeert (community-tools
//! zonder ondertekening). Een bestand mét een ongeldige handtekening wordt
//! altijd geweigerd.

use std::path::Path;

/// Resultaat van de WinVerifyTrust-controle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authenticode {
    /// Geldige handtekening met een vertrouwde keten (WinVerifyTrust gaf 0).
    Valid,
    /// Geen handtekening aanwezig (TRUST_E_NOSIGNATURE).
    NotSigned,
    /// Handtekening aanwezig maar ongeldig of niet vertrouwd.
    Invalid(i32),
}

/// Controleer de Authenticode-handtekening van een bestand.
/// Alleen op Windows; op andere platformen is er geen Authenticode.
#[cfg(windows)]
pub fn verify(path: &Path) -> Authenticode {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{HWND, TRUST_E_NOSIGNATURE};
    use windows_sys::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
        WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_VERIFY,
        WTD_UI_NONE, WTD_USE_DEFAULT_OSVER_CHECK,
    };

    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(std::iter::once(0)).collect();
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        pPolicyCallbackData: std::ptr::null_mut(),
        pSIPClientData: std::ptr::null_mut(),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file_info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        hWVTStateData: std::ptr::null_mut(),
        pwszURLReference: std::ptr::null_mut(),
        dwProvFlags: WTD_USE_DEFAULT_OSVER_CHECK,
        dwUIContext: 0,
        pSignatureSettings: std::ptr::null_mut(),
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let result = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut() as HWND,
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut core::ffi::c_void,
        )
    };
    match result {
        0 => Authenticode::Valid,
        TRUST_E_NOSIGNATURE => Authenticode::NotSigned,
        other => Authenticode::Invalid(other),
    }
}

#[cfg(not(windows))]
pub fn verify(_path: &Path) -> Authenticode {
    // Geen Authenticode buiten Windows.
    Authenticode::NotSigned
}

/// Mag dit gedownload bestand gestart worden?
///
/// - `Valid`: ja.
/// - `NotSigned`: alleen als de minisign-controle klopt of de tool expliciet
///   `allow_unsigned` heeft in de catalogus.
/// - `Invalid`: nee, nooit.
pub fn allowed(result: Authenticode, minisign_verified: bool, allow_unsigned: bool) -> bool {
    match result {
        Authenticode::Valid => true,
        Authenticode::NotSigned => minisign_verified || allow_unsigned,
        Authenticode::Invalid(_) => false,
    }
}

/// Poort voor `download_verified`: controleer een gedownload `.exe`/`.msi` vóór
/// het starten. Faalt de controle, dan is het bestand al verwijderd door de
/// aanroeper. Buiten Windows is er geen Authenticode en slaagt de poort.
#[cfg(windows)]
pub fn gate(path: &Path, minisign_verified: bool, allow_unsigned: bool) -> Result<(), String> {
    gate_result(verify(path), minisign_verified, allow_unsigned)
}

#[cfg(not(windows))]
pub fn gate(_path: &Path, _minisign_verified: bool, _allow_unsigned: bool) -> Result<(), String> {
    Ok(())
}

/// De regel achter de poort, los van WinVerifyTrust (zo op elk platform te
/// testen).
fn gate_result(result: Authenticode, minisign_verified: bool, allow_unsigned: bool) -> Result<(), String> {
    if allowed(result, minisign_verified, allow_unsigned) {
        return Ok(());
    }
    Err(match result {
        Authenticode::NotSigned => {
            "Het gedownloade installatiebestand is niet ondertekend; er is niets gestart.".to_string()
        }
        Authenticode::Invalid(code) => format!(
            "De handtekening van het gedownloade bestand is ongeldig (code {code:#010x}); er is niets gestart."
        ),
        Authenticode::Valid => unreachable!("geldige handtekening is toegestaan"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_signature_is_always_allowed() {
        assert!(allowed(Authenticode::Valid, false, false));
        assert!(allowed(Authenticode::Valid, true, false));
    }

    #[test]
    fn unsigned_needs_minisign_or_explicit_opt_in() {
        assert!(!allowed(Authenticode::NotSigned, false, false));
        assert!(allowed(Authenticode::NotSigned, true, false));
        assert!(allowed(Authenticode::NotSigned, false, true));
    }

    #[test]
    fn invalid_signature_is_never_allowed() {
        assert!(!allowed(Authenticode::Invalid(-2146762496), false, false));
        assert!(!allowed(Authenticode::Invalid(-2146762496), true, true));
    }

    #[test]
    fn gate_result_reports_why() {
        assert!(gate_result(Authenticode::NotSigned, false, false).is_err());
        assert!(gate_result(Authenticode::NotSigned, true, false).is_ok());
        assert!(gate_result(Authenticode::NotSigned, false, true).is_ok());
        assert!(gate_result(Authenticode::Invalid(-2146762496), true, true).is_err());
        let err = gate_result(Authenticode::NotSigned, false, false).unwrap_err();
        assert!(err.contains("niet ondertekend"), "{err}");
        let err = gate_result(Authenticode::Invalid(-2146762496), false, false).unwrap_err();
        assert!(err.contains("ongeldig"), "{err}");
    }

    #[cfg(windows)]
    #[test]
    fn gate_refuses_a_file_without_a_valid_signature() {
        // Een pad dat niet bestaat heeft in elk geval geen geldige handtekening.
        assert!(gate(Path::new("x.exe"), false, false).is_err());
    }
}
