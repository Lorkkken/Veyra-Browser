use super::{chrome::UI, report};
use crate::{
    navigation::{self, HOME},
    settings,
};
use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::*,
};

pub const TIMER: usize = 92;
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct SessionManager {
    urls: Vec<String>,
    active: usize,
    bounds: Option<[i32; 4]>,
    pub maximized: bool,
}

// Never checkpoint credentials, fragments, query strings or common secret-bearing paths.
fn safe(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    if path.len() > 4096 || !navigation::is_web_url(path) || path == crate::downloads::PANEL {
        return HOME.into();
    }
    // Inspect escaped separators and secret markers too, without rewriting the URL.
    let lower = windows::Foundation::Uri::UnescapeComponent(&windows::core::HSTRING::from(path))
        .map_or_else(
            |_| path.to_ascii_lowercase(),
            |s| s.to_string_lossy().to_ascii_lowercase(),
        );
    if [
        "token",
        "password",
        "secret",
        "oauth",
        "reset",
        "magic-link",
        "logout",
        "authorize",
        "callback",
        "sessionid",
    ]
    .iter()
    .any(|key| lower.contains(key))
        || lower
            .split('/')
            .skip(3)
            .any(|s| s.len() > 64 || s.contains(['@', ';', '=']))
    {
        return HOME.into();
    }
    path.into()
}
fn placement() -> WINDOWPLACEMENT {
    WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    }
}
pub fn restore(hwnd: HWND) -> Option<usize> {
    let mut saved = settings::read(|p| p.session.clone())?;
    if let Some([left, top, right, bottom]) = saved.bounds
        && (320..=32768).contains(&right.saturating_sub(left))
        && (160..=32768).contains(&bottom.saturating_sub(top))
    {
        let mut pos = placement();
        pos.rcNormalPosition = RECT {
            left,
            top,
            right,
            bottom,
        };
        pos.showCmd = SW_HIDE.0 as u32;
        // SetWindowPlacement corrects off-screen positions after monitor removal.
        unsafe {
            let _ = SetWindowPlacement(hwnd, &pos);
        }
    }
    if saved.urls.is_empty() {
        return None;
    }
    saved.active = saved.active.min(saved.urls.len() - 1);
    UI.with_borrow_mut(|s| {
        for url in &saved.urls {
            s.tabs.insert(usize::MAX, safe(url));
            s.tabs.pages.last_mut().unwrap().deferred = true;
        }
        s.tabs.active = saved.active;
        Some(saved.active)
    })
}
pub fn schedule(hwnd: HWND) {
    if settings::read(|p| p.session.is_some())
        && unsafe { SetTimer(Some(hwnd), TIMER, 350, None) } == 0
    {
        save(hwnd);
    }
}
pub fn save(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER);
    }
    if !settings::read(|p| p.session.is_some()) {
        return;
    }
    if let Err(e) = checkpoint(hwnd, false) {
        report(hwnd, e);
    }
}
fn record(p: &mut settings::Preferences, snapshot: SessionManager, install: bool) {
    if install && p.session.is_none() {
        p.resume_once = true;
    }
    p.session = Some(snapshot);
}
pub fn checkpoint(hwnd: HWND, install: bool) -> windows::core::Result<()> {
    let mut pos = placement();
    unsafe {
        GetWindowPlacement(hwnd, &mut pos)?;
    }
    let r = pos.rcNormalPosition;
    let snapshot = UI.with_borrow(|s| SessionManager {
        urls: s.tabs.pages.iter().map(|p| safe(&p.url)).collect(),
        active: s.tabs.active,
        bounds: Some([r.left, r.top, r.right, r.bottom]),
        maximized: pos.showCmd == SW_SHOWMAXIMIZED.0 as u32
            || pos.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0,
    });
    if settings::read(|p| p.session.as_ref() != Some(&snapshot)) {
        settings::change(|p| {
            record(p, snapshot, install);
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_checkpoint_preserves_startup_policy() {
        for enabled in [false, true] {
            let mut p = settings::Preferences {
                session: enabled.then(Default::default),
                ..Default::default()
            };
            let snapshot = SessionManager {
                urls: vec![HOME.into(), settings::GENERAL.into()],
                active: 1,
                ..Default::default()
            };
            record(&mut p, snapshot.clone(), true);
            let restored: settings::Preferences =
                serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
            assert_eq!(restored.session, Some(snapshot));
            assert_eq!(restored.resume_once, !enabled);
        }
    }
    #[test]
    fn checkpoint_drops_secrets_and_recovers_order() {
        let _apt = crate::app::Apartment::init().unwrap();
        for bad in [
            "https://user:pass@site.org/",
            "file:///tmp/x",
            "https://site.org/reset/key",
            "https://site.org/%74oken/key",
            "about:blank",
        ] {
            assert_eq!(safe(bad), HOME)
        }
        let state = SessionManager {
            urls: vec![safe("https://site.org/a?q=secret#key"), HOME.into()],
            active: 1,
            ..Default::default()
        };
        let json = serde_json::to_string(&state).unwrap();
        assert!(!json.contains("secret"));
        assert_eq!(
            serde_json::from_str::<SessionManager>(&json).unwrap(),
            state
        );
        assert_eq!(state.urls[0], "https://site.org/a");
    }
}
