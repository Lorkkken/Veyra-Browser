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
            Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETSEL},
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Result, w},
};

thread_local! {
    static OPTIONS:std::cell::RefCell<Vec<String>>=const{std::cell::RefCell::new(Vec::new())};
    static EDIT:Cell<HWND>=Cell::default();
    static FONT:Cell<HFONT>=Cell::default();
    static BRUSH:Cell<HBRUSH>=Cell::default();
    static COLORS:Cell<(u32,u32)>=Cell::default();
    static DPI:Cell<u32>=Cell::default();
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
                cancel(parent);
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
    UI.with_borrow(|s| s.scheme.palette())
}
fn rgb(value: u32) -> COLORREF {
    COLORREF(value.swap_bytes() >> 8)
}
pub fn color(wp: WPARAM) -> LRESULT {
    let dc = HDC(wp.0 as _);
    let (text, background) = COLORS.get();
    unsafe {
        let _ = SetTextColor(dc, rgb(text));
        let _ = SetBkColor(dc, rgb(background));
    }
    LRESULT(BRUSH.get().0 as _)
}
pub fn sync_colors(text: u32, background: u32) {
    let edit = EDIT.get();
    if edit.is_invalid() || (COLORS.get() == (text, background) && !BRUSH.get().is_invalid()) {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(rgb(background));
        if !brush.is_invalid() {
            COLORS.set((text, background));
            let _ = DeleteObject(BRUSH.replace(brush).into());
            let _ = InvalidateRect(Some(edit), None, false);
        }
    }
}
pub fn edit(hwnd: HWND) -> Result<()> {
    let Some(url) = UI.with_borrow(|s| s.tabs.current().map(|p| p.url.clone())) else {
        return Ok(());
    };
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
            SendMessageW(
                edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(w!("Поиск или адрес").as_ptr() as isize)),
            );
        }
        if !editing() {
            let palette = palette();
            sync_colors(palette.text, palette.address);
            let text = if url == crate::new_tab::URL || crate::downloads::is_page(&url) {
                ""
            } else {
                &url
            };
            SetWindowTextW(edit, &HSTRING::from(text))?;
        }
        position(hwnd, edit)?;
        let _ = SetFocus(Some(edit));
        chrome::update(hwnd, |s| s.editing = true);
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
    Ok(())
}
pub fn relayout(hwnd: HWND) -> Result<()> {
    let edit = EDIT.get();
    if !edit.is_invalid() && unsafe { IsWindowVisible(edit).as_bool() } {
        position(hwnd, edit)?;
    }
    Ok(())
}

fn position(hwnd: HWND, edit: HWND) -> Result<()> {
    let bounds = chrome::layout(hwnd).address_text();
    let dpi = frame::dpi(hwnd);
    let px = |x| pixels(x, dpi);
    unsafe {
        if DPI.get() != dpi {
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
            if !font.is_invalid() {
                DPI.set(dpi);
                SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
                let _ = DeleteObject(FONT.replace(font).into());
            }
        }
        let height = 20.;
        SetWindowPos(
            edit,
            Some(HWND_TOP),
            px(bounds.left),
            px(bounds.top + (ADDRESS_HEIGHT - height) / 2.),
            px(bounds.right) - px(bounds.left),
            px(height),
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        )
    }
}
pub const TIMER: usize = 93;
fn text() -> String {
    let edit = EDIT.get();
    let mut buf = vec![0; unsafe { GetWindowTextLengthW(edit) } as usize + 1];
    let n = unsafe { GetWindowTextW(edit, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}
fn cancel(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER);
    }
    if super::popup::suggesting() {
        super::popup::close();
    }
    OPTIONS.take();
}
pub fn changed(hwnd: HWND) {
    cancel(hwnd);
    if editing() && crate::settings::read(|p| p.suggestions) {
        unsafe {
            SetTimer(Some(hwnd), TIMER, 200, None);
        }
    }
}
pub fn suggest(hwnd: HWND) -> Result<()> {
    cancel(hwnd);
    if editing() {
        let values = crate::suggestions::suggest(&text());
        if !values.is_empty() {
            super::popup::suggestions(hwnd, &values)?;
            OPTIONS.set(values);
        }
    }
    Ok(())
}
pub fn choose(hwnd: HWND, i: usize) -> Result<()> {
    let value = OPTIONS.with_borrow(|v| v.get(i).cloned());
    if let Some(value) = value {
        unsafe {
            SetWindowTextW(EDIT.get(), &HSTRING::from(value))?;
        }
        finish(hwnd, true)?;
    }
    Ok(())
}
pub fn key(hwnd: HWND, key: usize, shift: bool) -> Result<bool> {
    use super::popup;
    if !popup::suggesting() {
        return Ok(false);
    }
    match key {
        38 | 40 => popup::step(key == 40),
        27 => cancel(hwnd),
        13 => {
            if let Some(i) = popup::selected() {
                choose(hwnd, i)?;
            } else {
                return Ok(false);
            }
        }
        46 if shift => {
            if let Some(value) =
                popup::selected().and_then(|i| OPTIONS.with_borrow(|v| v.get(i).cloned()))
            {
                crate::suggestions::forget(Some(&value))?;
                suggest(hwnd)?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}
pub fn finish(hwnd: HWND, submit: bool) -> Result<()> {
    let edit = EDIT.get();
    if !editing() {
        return Ok(());
    }
    if submit {
        let Some(url) = navigation::resolve(&text()) else {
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
