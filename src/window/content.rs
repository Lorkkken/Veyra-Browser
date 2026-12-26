//! A single clipped Win32 parent shared by the windowed WebView2 controllers.
use super::{chrome::UI, frame};
use crate::{
    theme::{self, radius},
    ui::layout::pixels,
};
use std::cell::Cell;
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{Error, Result, w},
};
thread_local! {static HOST:Cell<HWND>=Cell::default();}
pub fn host() -> HWND {
    HOST.get()
}
pub fn background() -> u32 {
    UI.with_borrow(|s| theme::palette(s.dark).content)
}
pub fn create(owner: HWND) -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("VeyraContent"),
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        HOST.set(CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            w!(""),
            WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE,
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            Some(class.hInstance),
            None,
        )?);
    }
    layout(owner)
}
pub fn round(hwnd: HWND, width: i32, height: i32, r: f32, dpi: u32) -> Result<()> {
    let d = pixels(2. * r, dpi);
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, d, d);
        if region.is_invalid() {
            return Err(Error::from_thread());
        }
        // Ownership transfers to USER32 only on success.
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let error = Error::from_thread();
            let _ = DeleteObject(region.into());
            return Err(error);
        }
    }
    Ok(())
}
pub fn layout(owner: HWND) -> Result<()> {
    if host().is_invalid() || unsafe { IsIconic(owner) }.as_bool() {
        return Ok(());
    }
    let client = frame::client(owner);
    let top = frame::header(owner).bottom;
    let height = (client.bottom - top).max(1);
    unsafe {
        SetWindowPos(
            host(),
            None,
            0,
            top,
            client.right,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )?;
    }
    round(
        host(),
        client.right,
        height,
        radius::CONTENT,
        frame::dpi(owner),
    )
}
pub fn paint(dc: HDC, rect: &RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(color.swap_bytes() >> 8));
        FillRect(dc, rect, brush);
        let _ = DeleteObject(brush.into());
    }
}
pub fn invalidate(owner: HWND) {
    unsafe {
        if !host().is_invalid() {
            let _ = InvalidateRect(Some(host()), None, false);
        }
        let _ = InvalidateRect(Some(owner), None, false);
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            paint(dc, &ps.rcPaint, background());
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
