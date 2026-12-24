//! De handtekening van Windows (Authenticode) op een gedownloade setup, nagekeken
//! voordat hij start. Een programma dat een ongetekende setup downloadt en start, lijkt
//! voor een virusscanner op een virus (openaec-installer#44).
//!
//! Zonder handtekening mag een setup alleen starten als de handtekening van de maker
//! klopt (`signature.rs`), of als de catalogus zegt dat de app er geen heeft. Een
//! handtekening die niet klopt, gaat nooit door.

use crate::problem::Problem;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Signature {
    Valid,
    Missing,
    /// De code van Windows.
    Wrong(i32),
}

/// `trusted`: de setup mag ook zonder handtekening van Windows.
pub fn check(setup: &Path, trusted: bool) -> Result<(), Problem> {
    // Buiten Windows bestaat deze handtekening niet.
    #[cfg(windows)]
    {
        // Eerst met wat Windows al weet. Het web op voor de certificaten kan achter een
        // strenge firewall twintig seconden duren.
        let known = verify(setup, true);
        judge(if known == Signature::Valid { known } else { verify(setup, false) }, trusted)
    }
    #[cfg(not(windows))]
    {
        let _ = (setup, trusted);
        Ok(())
    }
}

const CRYPT_E_FILE_ERROR: i32 = 0x8009_2003_u32 as i32;

#[cfg_attr(not(windows), allow(dead_code))]
fn judge(signature: Signature, trusted: bool) -> Result<(), Problem> {
    match signature {
        Signature::Valid => Ok(()),
        Signature::Missing if trusted => Ok(()),
        Signature::Missing => Err(Problem::NotSigned),
        // Windows kon het bestand niet lezen: dat zegt niets over de handtekening.
        Signature::Wrong(code) if code == CRYPT_E_FILE_ERROR || (code as u32) >> 16 == 0x8007 => Err(Problem::failed("signature", format!("{code:#010x}"))),
        Signature::Wrong(code) => Err(Problem::BadSignature { detail: format!("{code:#010x}") }),
    }
}

#[cfg(windows)]
fn verify(path: &Path, offline: bool) -> Signature {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{HWND, TRUST_E_NOSIGNATURE};
    use windows_sys::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
        WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_IGNORE,
        WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_UI_NONE, WTD_USE_DEFAULT_OSVER_CHECK,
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
        dwStateAction: WTD_STATEACTION_IGNORE,
        hWVTStateData: std::ptr::null_mut(),
        pwszURLReference: std::ptr::null_mut(),
        dwProvFlags: WTD_USE_DEFAULT_OSVER_CHECK | if offline { WTD_CACHE_ONLY_URL_RETRIEVAL } else { 0 },
        dwUIContext: 0,
        pSignatureSettings: std::ptr::null_mut(),
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: alles waar deze structuur naar wijst, leeft langer dan de aanroep.
    let result = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut() as HWND,
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut core::ffi::c_void,
        )
    };
    match result {
        0 => Signature::Valid,
        TRUST_E_NOSIGNATURE => Signature::Missing,
        other => Signature::Wrong(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_signature_never_starts() {
        assert_eq!(judge(Signature::Valid, false), Ok(()));
        assert_eq!(judge(Signature::Missing, true), Ok(()));
        assert_eq!(judge(Signature::Missing, false), Err(Problem::NotSigned));
        assert_eq!(judge(Signature::Wrong(-2146762496), true), Err(Problem::BadSignature { detail: "0x800b0100".into() }));
        assert!(matches!(judge(Signature::Wrong(CRYPT_E_FILE_ERROR), true), Err(Problem::Failed { .. })));
    }

    #[cfg(windows)]
    #[test]
    fn a_file_without_a_signature_does_not_start() {
        let own = std::env::current_exe().unwrap();
        assert!(check(&own, false).is_err());
    }
}
