use super::{
    chrome::{self, UI},
    frame, pages,
};
use crate::{
    navigation,
    theme::{self, metrics::*},
    ui::layout::pixels,
};
use std::cell::Cell;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Controls::{EM_SETLIMITTEXT, EM_SETSEL},
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Result, w},
};

thread_local! {
    static EDIT:Cell<HWND>=Cell::default();
    static FONT:Cell<HFONT>=Cell::default();
    static BRUSH:Cell<HBRUSH>=Cell::default();
}
pub fn editing() -> bool {
    let edit = EDIT.get();
    !edit.is_invalid() && unsafe { IsWindowVisible(edit).as_bool() && GetFocus() == edit }
}
pub fn hide() {
    let edit = EDIT.get();
    if !edit.is_invalid() && unsafe { IsWindowVisible(edit).as_bool() } {
        unsafe {
            let _ = ShowWindow(edit, SW_HIDE);
            UI.with_borrow_mut(|s| s.editing = false);
            if let Ok(parent) = GetParent(edit) {
                chrome::invalidate(parent);
            }
        }
    }
}
pub fn release() {
    EDIT.take();
    unsafe {
        let _ = DeleteObject(FONT.take().into());
        let _ = DeleteObject(BRUSH.take().into());
    }
}
fn palette() -> &'static theme::Palette {
    if UI.with_borrow(|s| s.dark) {
        &theme::DARK
    } else {
        &theme::LIGHT
    }
}
fn rgb(value: u32) -> COLORREF {
    COLORREF(value.swap_bytes() >> 8)
}
pub fn color(wp: WPARAM) -> LRESULT {
    let dc = HDC(wp.0 as _);
    unsafe {
        let _ = SetTextColor(dc, rgb(palette().text));
        let _ = SetBkColor(dc, rgb(palette().address));
    }
    LRESULT(BRUSH.get().0 as _)
}
pub fn edit(hwnd: HWND) -> Result<()> {
    let Some(url) = UI.with_borrow(|s| s.tabs.current().map(|p| p.url.clone())) else {
        return Ok(());
    };
    let r = chrome::layout(hwnd).address_text();
    let dpi = frame::dpi(hwnd);
    let px = |x| pixels(x, dpi);
    unsafe {
        let mut edit = EDIT.get();
        if edit.is_invalid() {
            edit = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                None,
                None,
            )?;
            EDIT.set(edit);
            SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(32768)), None);
        }
        let font = CreateFontW(
            -px(TEXT),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            crate::ui::font_family(),
        );
        SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
        let _ = DeleteObject(FONT.replace(font).into());
        let _ = DeleteObject(
            BRUSH
                .replace(CreateSolidBrush(rgb(palette().address)))
                .into(),
        );
        if !editing() {
            let text = if url == crate::new_tab::URL || crate::downloads::is_page(&url) {
                ""
            } else {
                &url
            };
            SetWindowTextW(edit, &HSTRING::from(text))?;
        }
        SetWindowPos(
            edit,
            Some(HWND_TOP),
            px(r.left),
            px(r.top + (ADDRESS_HEIGHT - 20.) / 2.),
            px(r.right) - px(r.left),
            px(20.),
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        )?;
        let _ = SetFocus(Some(edit));
        chrome::update(hwnd, |s| s.editing = true);
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
    Ok(())
}
pub fn finish(hwnd: HWND, submit: bool) -> Result<()> {
    let edit = EDIT.get();
    if !editing() {
        return Ok(());
    }
    if submit {
        let mut buf = vec![0; unsafe { GetWindowTextLengthW(edit) } as usize + 1];
        let n = unsafe { GetWindowTextW(edit, &mut buf) };
        let Some(url) = navigation::resolve(&String::from_utf16_lossy(&buf[..n as usize])) else {
            unsafe {
                SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            return Ok(());
        };
        if let Some(view) = pages::engine() {
            view.navigate(&url)?;
        } else {
            chrome::update(hwnd, |s| {
                if let Some(page) = s.tabs.pages.get_mut(s.tabs.active) {
                    page.source(&url);
                }
            });
        }
    }
    hide();
    if let Some(view) = pages::engine() {
        view.focus()?;
    }
    Ok(())
}
