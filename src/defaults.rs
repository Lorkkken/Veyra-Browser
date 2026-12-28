use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{Error, HSTRING, PWSTR, Result, w},
};
pub struct Status {
    pub description: String,
    pub needs_prompt: bool,
}
fn association(key: &str) -> Option<bool> {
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
    (hr.0 == 0).then(|| {
        String::from_utf16_lossy(&buf)
            .trim_end_matches('\0')
            .eq_ignore_ascii_case("VeyraHTML")
    })
}
pub fn status() -> Status {
    let keys = ["http", "https", ".htm", ".html"];
    let owners = keys.map(association);
    let description = keys
        .into_iter()
        .zip(owners)
        .map(|(key, owner)| {
            let text = match owner {
                Some(true) => "Veyra",
                Some(false) => "другое приложение",
                None => "не определено",
            };
            format!("{key} — {text}")
        })
        .collect::<Vec<_>>()
        .join(" · ");
    Status {
        description,
        needs_prompt: owners[..2].contains(&Some(false)),
    }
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
        assert!(status().description.contains(kind));
    }
    assert!(!script.contains("UserChoice"));
}
