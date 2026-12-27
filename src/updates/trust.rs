use std::path::Path;
use windows::{
    Win32::{
        Foundation::{HWND, TRUST_E_NOSIGNATURE},
        Security::{Cryptography::*, WinTrust::*},
        Storage::FileSystem::*,
    },
    core::{HSTRING, PCWSTR, w},
};

pub fn product_version(path: &Path) -> Result<String, String> {
    let path = HSTRING::from(path.as_os_str());
    let err = "Не удалось прочитать ProductVersion EXE";
    // VerQueryValue returns a UTF-16 slice into the live version resource buffer.
    unsafe {
        let n = GetFileVersionInfoSizeW(&path, None);
        if n == 0 || n > 1048576 {
            return Err(err.into());
        }
        let mut buf = vec![0u32; n.div_ceil(4) as usize];
        GetFileVersionInfoW(&path, None, n, buf.as_mut_ptr().cast()).map_err(|_| err)?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0;
        // Veyra uses en-US, Inno Setup uses language-neutral version strings.
        let found = [
            w!(r"\StringFileInfo\040904B0\ProductVersion"),
            w!(r"\StringFileInfo\000004b0\ProductVersion"),
        ]
        .into_iter()
        .any(|key| VerQueryValueW(buf.as_ptr().cast(), key, &mut ptr, &mut len).as_bool());
        if !found || ptr.is_null() || len == 0 || len > 256 {
            return Err(err.into());
        }
        Ok(
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr.cast(), len as usize - 1))
                .trim()
                .into(),
        )
    }
}
pub fn signature(path: &Path) -> Result<bool, String> {
    let path = HSTRING::from(path.as_os_str());
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // Provider pointers are borrowed exclusively between VERIFY and CLOSE.
    unsafe {
        let status = WinVerifyTrustEx(HWND::default(), &mut policy, &mut data);
        let publisher = if status == 0 {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            let signer = if provider.is_null() {
                std::ptr::null_mut()
            } else {
                WTHelperGetProvSignerFromChain(provider, 0, false, 0)
            };
            let mut name = [0u16; 256];
            if !signer.is_null()
                && let Some(cert) = WTHelperGetProvCertFromChain(signer, 0).as_ref()
                && !cert.pCert.is_null()
            {
                CertGetNameStringW(
                    cert.pCert,
                    CERT_NAME_SIMPLE_DISPLAY_TYPE,
                    0,
                    None,
                    Some(&mut name),
                );
            }
            String::from_utf16_lossy(&name).trim_end_matches('\0') == env!("CARGO_PKG_AUTHORS")
        } else {
            false
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrustEx(HWND::default(), &mut policy, &mut data);
        if status == TRUST_E_NOSIGNATURE.0 {
            Ok(false)
        } else if publisher {
            Ok(true)
        } else {
            Err("Недействительная подпись или неизвестный издатель".into())
        }
    }
}
