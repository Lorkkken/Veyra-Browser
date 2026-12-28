use crate::{theme::metrics::*, ui::layout::pixels};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::*,
    },
};

pub fn point(param: LPARAM) -> POINT {
    POINT {
        x: param.0 as i16 as i32,
        y: (param.0 >> 16) as i16 as i32,
    }
}
pub fn client_point(hwnd: HWND, param: LPARAM) -> LPARAM {
    let mut point = point(param);
    unsafe {
        let _ = ScreenToClient(hwnd, &mut point);
    }
    LPARAM(((point.y as u16 as u32) << 16 | point.x as u16 as u32) as isize)
}

pub fn client(hwnd: HWND) -> RECT {
    let mut bounds = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut bounds);
    }
    bounds
}

pub fn dpi(hwnd: HWND) -> u32 {
    unsafe { GetDpiForWindow(hwnd) }.max(1)
}

pub fn header(hwnd: HWND) -> RECT {
    let mut area = client(hwnd);
    let dpi = dpi(hwnd);
    let height = super::chrome::UI.with_borrow(|state| {
        let bar = if state.bookmarks_visible() { BAR } else { 0. };
        let prompt = if state.default_prompt {
            crate::ui::layout::Layout::prompt_height(area.right as f32 * BASE_DPI / dpi as f32)
        } else {
            0.
        };
        HEADER + bar + prompt
    });
    area.bottom = area.bottom.min(pixels(height, dpi));
    area
}

// WM_NCCALCSIZE passes a RECT on creation and NCCALCSIZE_PARAMS on
// resize. Both start with the proposed RECT. Keep the three resize borders.
pub unsafe fn calculate(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let rect = lp.0 as *mut RECT;
        let top = (*rect).top;
        DefWindowProcW(hwnd, WM_NCCALCSIZE, wp, lp);
        let inset = if IsZoomed(hwnd).as_bool() {
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi(hwnd))
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi(hwnd))
        } else {
            0
        };
        (*rect).top = top + inset;
    }
    LRESULT(0)
}

pub fn hit_test(hwnd: HWND, lp: LPARAM) -> LRESULT {
    let mut pt = point(lp);
    let bounds = client(hwnd);
    let dpi = dpi(hwnd);
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
        if pt.x < 0 || pt.x >= bounds.right || pt.y >= bounds.bottom || pt.y < 0 {
            return DefWindowProcW(hwnd, WM_NCHITTEST, WPARAM(0), lp);
        }
        if pt.y < pixels(GAP, dpi) && !IsZoomed(hwnd).as_bool() {
            let corner = pixels(EDGE, dpi);
            let edge = if pt.x < corner {
                HTTOPLEFT
            } else if pt.x >= bounds.right - corner {
                HTTOPRIGHT
            } else {
                HTTOP
            };
            return LRESULT(edge as isize);
        }
    }
    if pt.y < pixels(STRIP, dpi) {
        let layout = super::chrome::layout(hwnd);
        match super::chrome::hit(&layout, pt.x, pt.y) {
            Some(crate::ui::layout::Button::Maximize) => return LRESULT(HTMAXBUTTON as isize),
            None => return LRESULT(HTCAPTION as isize),
            _ => {}
        }
    }
    LRESULT(HTCLIENT as isize)
}
