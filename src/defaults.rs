use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{Error, HSTRING, PWSTR, Result, w},
};
pub fn status() -> String {
    ["http", "https", ".htm", ".html"]
        .map(|key| {
            let mut buf = [0u16; 2048];
            let mut len = buf.len() as u32;
            let flag = if key.starts_with('.') {
                ASSOCF(0)
            } else {
                ASSOCF_IS_PROTOCOL
            };
            let hr = unsafe {
                AssocQueryStringW(
                    flag,
                    ASSOCSTR_PROGID,
                    &HSTRING::from(key),
                    None,
                    Some(PWSTR(buf.as_mut_ptr())),
                    &mut len,
                )
            };
            let result = if hr.0 != 0 {
                "не определено"
            } else if String::from_utf16_lossy(&buf)
                .trim_end_matches('\0')
                .eq_ignore_ascii_case("VeyraHTML")
            {
                "Veyra"
            } else {
                "другое приложение"
            };
            format!("{key} — {result}")
        })
        .join(" · ")
}
pub fn open(hwnd: HWND) -> Result<()> {
    if unsafe {
        ShellExecuteW(
            Some(hwnd),
            w!("open"),
            w!("ms-settings:defaultapps"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    }
    .0 as isize
        <= 32
    {
        return Err(Error::new(E_FAIL, "Не удалось открыть параметры Windows"));
    }
    Ok(())
}

#[test]
fn registration_contract() {
    let script = include_str!("../packaging/veyra.iss");
    for kind in ["http", "https", ".htm", ".html"] {
        assert!(script.contains(&format!("ValueName: \"{kind}\"; ValueData: \"VeyraHTML\"")));
        assert!(status().contains(kind));
    }
    assert!(!script.contains("UserChoice"));
}
