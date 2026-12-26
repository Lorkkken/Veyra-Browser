use super::{UI, command, pages, report};
use crate::{
    animation::{self, Tween},
    downloads,
    engine::Engine,
    theme::metrics::*,
    ui::layout::{Button, pixels},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{
            ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{Error, PCWSTR, Result, w},
};

const REVEAL: u32 = WM_APP + 10;
const FADE: usize = 1;
const FALLBACK: usize = 2;
const CLASS: PCWSTR = w!("VeyraDownloadsPanel");

thread_local! {
    static OPACITY:Cell<Option<Tween>>=const{Cell::new(None)};
static CLOSING:Cell<bool>=const{Cell::new(false)};
static HWND_PANEL: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static CONTROLLER: RefCell<Option<Rc<Engine>>> = const { RefCell::new(None) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

pub fn view() -> Option<Rc<Engine>> {
    CONTROLLER.with_borrow(Clone::clone)
}

pub fn close() {
    let hwnd = HWND_PANEL.get();
    if !hwnd.is_invalid() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

// Fade the entire owned window including the WebView child, without blocking its STA.
pub fn dismiss() {
    let hwnd = HWND_PANEL.get();
    if hwnd.is_invalid() {
        return;
    }
    if OPACITY.get().is_none() || !animation::enabled() {
        close();
        return;
    }
    CLOSING.set(true);
    fade(hwnd);
}
fn fade(hwnd: HWND) {
    let Some(mut alpha) = OPACITY.get() else {
        return;
    };
    let closing = CLOSING.get();
    let running = alpha.advance(
        Instant::now(),
        if closing { 0. } else { 1. },
        if closing {
            animation::COLOR
        } else {
            animation::MEDIUM
        },
    );
    OPACITY.set(Some(alpha));
    unsafe {
        if SetLayeredWindowAttributes(
            hwnd,
            COLORREF(0),
            (alpha.value * 255.).round() as u8,
            LWA_ALPHA,
        )
        .is_ok()
            && running
            && SetTimer(Some(hwnd), FADE, animation::FRAME, None) != 0
        {
            return;
        }
        let _ = KillTimer(Some(hwnd), FADE);
        if closing {
            close()
        } else {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
    }
}
fn reveal(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), FALLBACK);
        if IsWindowVisible(hwnd).as_bool() {
            return;
        }
        if animation::enabled()
            && SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA).is_ok()
        {
            OPACITY.set(Some(Tween::new(Instant::now(), 0.)));
            fade(hwnd);
        } else {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    if let Some(engine) = view() {
        let _ = engine.focus();
    }
}
pub fn toggle(owner: HWND) -> Result<()> {
    if !HWND_PANEL.get().is_invalid() {
        if CLOSING.replace(false) {
            fade(HWND_PANEL.get())
        } else {
            dismiss()
        }
        return Ok(());
    }
    let Some(env) = pages::environment() else {
        return Ok(());
    };
    let hwnd = create(owner)?;
    let area = super::super::frame::client(hwnd);
    if let Err(e) = super::super::content::round(
        hwnd,
        area.right,
        area.bottom,
        crate::theme::radius::PANEL,
        super::super::frame::dpi(hwnd),
    ) {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return Err(e);
    }
    HWND_PANEL.set(hwnd);
    let generation = GENERATION.get().wrapping_add(1);
    GENERATION.set(generation);
    let result = env.create(hwnd, super::super::content::background(), move |result| {
        if GENERATION.get() != generation || HWND_PANEL.get() != hwnd {
            return;
        }
        if let Err(error) = result.and_then(|engine| attach(owner, hwnd, engine)) {
            close();
            report(owner, error);
        }
    });
    if result.is_err() {
        close();
    }
    result
}

fn attach(owner: HWND, hwnd: HWND, engine: Engine) -> Result<()> {
    engine.restrict_panel()?;
    engine.accelerators(move |key| match key {
        0x4A => super::super::keys::post(owner, key),
        0x1B => {
            command(owner, "close", true);
            true
        }
        _ => false,
    })?;
    engine.install_internal_pages(
        || UI.with_borrow(|s| s.dark),
        |_| {},
        move |value, is_panel| {
            if is_panel && HWND_PANEL.get() == hwnd {
                if value == "ready" {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), REVEAL, WPARAM(0), LPARAM(0));
                    }
                }
                command(owner, value, true);
            }
        },
    )?;
    engine.resize(super::super::frame::client(hwnd), true)?;
    engine.navigate(downloads::PANEL)?;
    let engine = Rc::new(engine);
    CONTROLLER.set(Some(engine));
    if unsafe { SetTimer(Some(hwnd), FALLBACK, 1000, None) } == 0 {
        reveal(hwnd)
    }
    Ok(())
}

fn create(owner: HWND) -> Result<HWND> {
    let layout = super::super::chrome::layout(owner);
    let dpi = super::super::frame::dpi(owner);
    let anchor = layout
        .buttons
        .iter()
        .find(|(button, _)| *button == Button::Downloads)
        .map(|(_, bounds)| bounds.right)
        .unwrap_or(layout.width);
    let mut point = POINT {
        x: pixels(anchor, dpi),
        y: pixels(HEADER, dpi),
    };
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        if !REGISTERED.get() {
            let class = WNDCLASSW {
                hInstance: instance,
                lpszClassName: CLASS,
                lpfnWndProc: Some(window_proc),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_thread());
            }
            REGISTERED.set(true);
        }
        let _ = ClientToScreen(owner, &mut point);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut width = pixels(DOWNLOAD_PANEL_WIDTH, dpi);
        let mut height = pixels(DOWNLOAD_PANEL_HEIGHT, dpi);
        let mut x = point.x - width;
        let mut y = point.y;
        if GetMonitorInfoW(
            MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        )
        .as_bool()
        {
            let work = monitor.rcWork;
            width = width.min(work.right - work.left);
            height = height.min(work.bottom - work.top);
            x = x.clamp(work.left, work.right - width);
            y = y.clamp(work.top, work.bottom - height);
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            w!("Veyra Downloads"),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            Some(owner),
            None,
            Some(instance),
            None,
        )
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        REVEAL => {
            // Populate the panel before the first frame instead of waiting for the progress timer.
            if let Some(engine) = view() {
                let dark = UI.with_borrow(|state| state.dark);
                let _ = engine.publish_downloads(|compact| {
                    super::MODEL.with_borrow(|model| model.payload(dark, compact))
                });
            }
            reveal(hwnd)
        }
        WM_TIMER if wp.0 == FALLBACK => reveal(hwnd),
        WM_TIMER if wp.0 == FADE => fade(hwnd),
        WM_DESTROY => {
            OPACITY.set(None);
            CLOSING.set(false);
            if HWND_PANEL.get() == hwnd {
                HWND_PANEL.take();
                drop(CONTROLLER.take());
            }
        }
        WM_SIZE | WM_MOVE => {
            if let Some(view) = view() {
                if message == WM_MOVE {
                    let _ = view.moved();
                } else {
                    let _ = view.resize(
                        super::super::frame::client(hwnd),
                        wp.0 != SIZE_MINIMIZED as usize,
                    );
                }
            }
        }
        WM_DPICHANGED => {
            // Win32 supplies a suggested outer rectangle in physical pixels.
            let rect = unsafe { *(lp.0 as *const windows::Win32::Foundation::RECT) };
            let _ = super::super::content::round(
                hwnd,
                rect.right - rect.left,
                rect.bottom - rect.top,
                crate::theme::radius::PANEL,
                wp.0 as u16 as u32,
            );
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wp, lp) },
    }
    LRESULT(0)
}
