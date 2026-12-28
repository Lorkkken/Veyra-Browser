use super::{chrome, pages, preferences};
use crate::{defaults, settings};
use std::{
    cell::{Cell, RefCell},
    sync::mpsc,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{Error, Result},
};

pub const DONE: u32 = WM_APP + 35;
thread_local! {
    static PENDING:RefCell<Option<mpsc::Receiver<defaults::Status>>>=const{RefCell::new(None)};
    static DISMISSED:Cell<bool>=const{Cell::new(false)};
    static RETURNING:Cell<bool>=const{Cell::new(false)};
    static AGAIN:Cell<bool>=const{Cell::new(false)};
}

fn visible(hwnd: HWND, show: bool) {
    if chrome::UI.with_borrow(|s| s.default_prompt) != show {
        chrome::update(hwnd, |s| s.default_prompt = show);
        super::layout(hwnd);
    }
}
pub fn check(hwnd: HWND) -> Result<()> {
    if PENDING.with_borrow(Option::is_some) {
        AGAIN.set(true);
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    let owner = hwnd.0 as usize;
    std::thread::Builder::new()
        .name("veyra-associations".into())
        .spawn(move || {
            let _apartment = crate::app::Apartment::init().ok();
            if tx.send(defaults::status()).is_ok() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(owner as _)), DONE, WPARAM(0), LPARAM(0));
                }
            }
        })
        .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    PENDING.set(Some(rx));
    Ok(())
}
pub fn startup(hwnd: HWND) -> Result<()> {
    if !settings::read(|p| p.hide_default_prompt) {
        check(hwnd)?;
    }
    Ok(())
}
pub fn complete(hwnd: HWND) -> Result<()> {
    let Some(status) = PENDING.with_borrow(|p| p.as_ref()?.try_recv().ok()) else {
        return Ok(());
    };
    PENDING.take();
    if AGAIN.replace(false) {
        return check(hwnd);
    }
    visible(
        hwnd,
        status.needs_prompt && !DISMISSED.get() && !settings::read(|p| p.hide_default_prompt),
    );
    for page in pages::views() {
        if page.preferences_url().is_ok_and(|s| s == settings::GENERAL) {
            let _ =
                page.publish_preferences(&serde_json::json!({"defaultStatus":status.description}));
        }
    }
    Ok(())
}
pub fn open(hwnd: HWND) -> Result<()> {
    RETURNING.set(true);
    defaults::open(hwnd).inspect_err(|_| RETURNING.set(false))
}
pub fn activated(hwnd: HWND) -> Result<()> {
    if RETURNING.replace(false) {
        check(hwnd)?;
    }
    Ok(())
}
pub fn later(hwnd: HWND) {
    DISMISSED.set(true);
    visible(hwnd, false);
}
pub fn enable(hwnd: HWND, enabled: bool) -> Result<()> {
    settings::change(|p| {
        p.hide_default_prompt = !enabled;
        Ok(())
    })?;
    DISMISSED.set(!enabled);
    if enabled {
        check(hwnd)?;
    } else {
        visible(hwnd, false);
    }
    preferences::refresh();
    Ok(())
}
