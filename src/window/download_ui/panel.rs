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
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint, ScreenToClient,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*},
    },
    core::{Error, PCWSTR, Result, w},
};

const REVEAL: u32 = WM_APP + 10;
const FADE: usize = 1;
const FALLBACK: usize = 2;
const CLASS: PCWSTR = w!("VeyraDownloadsPanel");

thread_local! {
    static SIZING: Cell<bool> = const {Cell::new(false)};
    static BORDER:RefCell<Option<super::edge::Edge>>=const{RefCell::new(None)};
    static OPACITY:Cell<Option<Tween>>=const{Cell::new(None)};
static CLOSING:Cell<bool>=const{Cell::new(false)};
static HWND_PANEL: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static CONTROLLER: RefCell<Option<Rc<Engine>>> = const { RefCell::new(None) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static ANCHOR: Cell<RECT> = Cell::default();
    static ANIMATE: Cell<bool> = const { Cell::new(false) };
}

pub fn view() -> Option<Rc<Engine>> {
    CONTROLLER.with_borrow(Clone::clone)
}
pub fn owns(hwnd: HWND) -> bool {
    !hwnd.is_invalid() && HWND_PANEL.get() == hwnd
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
    if OPACITY.get().is_none() || !ANIMATE.get() {
        close();
        return;
    }
    if CLOSING.replace(true) {
        return;
    }
    if let Some(view) = view() {
        let _ = view.panel_motion(false);
    }
    unsafe {
        let _ = EnableWindow(hwnd, false);
    }
    fade(hwnd);
}
fn sync_edge(hwnd: HWND) {
    let alpha = OPACITY.get().map_or(1., |a| a.value);
    BORDER.with_borrow(|edge| {
        if let Some(edge) = edge
            && let Err(e) = edge.show(hwnd, alpha)
            && let Ok(owner) = unsafe { GetWindow(hwnd, GW_OWNER) }
        {
            report(owner, e);
        }
    });
}
fn make_edge(hwnd: HWND) -> Result<()> {
    let scheme = UI.with_borrow(|s| s.scheme);
    if SIZING.replace(true) {
        return Ok(());
    }
    let edge = super::edge::Edge::new(hwnd, super::super::frame::dpi(hwnd), scheme.palette());
    SIZING.set(false);
    BORDER.set(Some(edge?));
    if unsafe { IsWindowVisible(hwnd) }.as_bool() {
        sync_edge(hwnd);
    }
    Ok(())
}
pub fn refresh_edge() {
    let hwnd = HWND_PANEL.get();
    if !hwnd.is_invalid()
        && let Err(e) = make_edge(hwnd)
    {
        close();
        super::super::report(hwnd, e);
    }
}
fn fade(hwnd: HWND) {
    let Some(mut alpha) = OPACITY.get() else {
        return;
    };
    let closing = CLOSING.get();
    let running = alpha.advance_with(
        Instant::now(),
        if closing { 0. } else { 1. },
        if !ANIMATE.get() {
            0
        } else if closing {
            animation::POPUP_CLOSE
        } else {
            animation::POPUP_OPEN
        },
        if closing {
            animation::ACCEL
        } else {
            animation::DECEL
        },
    );
    OPACITY.set(Some(alpha));
    position(hwnd, alpha.value);
    if unsafe { IsWindowVisible(hwnd) }.as_bool() {
        sync_edge(hwnd);
    }
    unsafe {
        if SetLayeredWindowAttributes(
            hwnd,
            COLORREF(0),
            (alpha.value * 255.).round() as u8,
            LWA_ALPHA,
        )
        .is_ok()
            && running
            && super::super::frame_clock::request(hwnd, FADE)
        {
            return;
        }
        super::super::frame_clock::cancel(hwnd, FADE);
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
        ANIMATE.set(animation::enabled());
        if ANIMATE.get() && SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA).is_ok() {
            OPACITY.set(Some(Tween::new(Instant::now(), 0.)));
            fade(hwnd);
        } else {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        sync_edge(hwnd);
    }
    if let Some(engine) = view() {
        let _ = engine.panel_motion(true);
        let _ = engine.focus();
    }
}
pub fn toggle(owner: HWND) -> Result<()> {
    if !HWND_PANEL.get().is_invalid() {
        if CLOSING.replace(false) {
            let hwnd = HWND_PANEL.get();
            unsafe {
                let _ = EnableWindow(hwnd, true);
                let _ = SetForegroundWindow(hwnd);
            }
            if let Some(view) = view() {
                let _ = view.panel_motion(true);
                let _ = view.focus();
            }
            fade(hwnd)
        } else {
            dismiss()
        }
        return Ok(());
    }
    let Some(env) = pages::environment() else {
        return Ok(());
    };
    let hwnd = create(owner)?;
    if let Err(e) = make_edge(hwnd) {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return Err(e);
    }
    HWND_PANEL.set(hwnd);
    super::super::chrome::update(owner, |state| state.downloads_open = true);
    let generation = GENERATION.get().wrapping_add(1);
    GENERATION.set(generation);
    let background = UI.with_borrow(|state| state.scheme.palette().surface);
    let result = env.create(hwnd, background, move |result| {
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
        || UI.with_borrow(|s| s.scheme),
        |_, _| {},
        move |value, is_panel| {
            if is_panel && HWND_PANEL.get() == hwnd {
                if value == "rendered" {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), REVEAL, WPARAM(0), LPARAM(0));
                    }
                } else {
                    command(owner, value, true);
                }
            }
        },
    )?;
    engine.resize(super::super::frame::client(hwnd), true)?;
    engine.navigate(downloads::PANEL)?;
    let engine = Rc::new(engine);
    CONTROLLER.set(Some(engine));
    if unsafe { SetTimer(Some(hwnd), FALLBACK, 5000, None) } == 0 {
        return Err(Error::from_thread());
    }
    Ok(())
}

fn anchor(owner: HWND) -> RECT {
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
        let _ = ClientToScreen(owner, &mut point);
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut width = pixels(DOWNLOAD_PANEL_WIDTH, dpi);
        let count = super::MODEL.with_borrow(|model| model.entries.len());
        let height_dip = if count == 0 {
            156.
        } else {
            (112. + 106. * count as f32).min(DOWNLOAD_PANEL_HEIGHT)
        };
        let mut height = pixels(height_dip, dpi);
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
        RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }
}

fn position(hwnd: HWND, progress: f32) {
    let bounds = ANCHOR.get();
    let offset = pixels(
        animation::POPUP_OFFSET * (1. - progress),
        super::super::frame::dpi(hwnd),
    );
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            bounds.left,
            bounds.top - offset,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

pub fn reposition(owner: HWND) {
    let hwnd = HWND_PANEL.get();
    if !hwnd.is_invalid() {
        let bounds = anchor(owner);
        if ANCHOR.replace(bounds) != bounds {
            position(hwnd, OPACITY.get().map_or(1., |opacity| opacity.value));
            if unsafe { IsWindowVisible(hwnd) }.as_bool() {
                sync_edge(hwnd);
            }
        }
    }
}

fn create(owner: HWND) -> Result<HWND> {
    let bounds = anchor(owner);
    ANCHOR.set(bounds);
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
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            w!("Veyra Downloads"),
            WS_POPUP | WS_CLIPCHILDREN,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            Some(owner),
            None,
            Some(instance),
            None,
        )
    }
}

fn clicked_button(hwnd: HWND, next: HWND) -> bool {
    unsafe {
        let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
        let mut pt = POINT::default();
        next == owner
            && !owner.is_invalid()
            && GetCursorPos(&mut pt).is_ok()
            && ScreenToClient(owner, &mut pt).as_bool()
            && super::super::chrome::layout(owner).hit(pt.x, pt.y) == Some(Button::Downloads)
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        REVEAL => reveal(hwnd),
        WM_TIMER if wp.0 == FALLBACK => close(),
        WM_TIMER if wp.0 == FADE => {
            super::super::frame_clock::cancel(hwnd, FADE);
            fade(hwnd)
        }
        WM_SETTINGCHANGE => {
            ANIMATE.set(animation::enabled());
            if OPACITY.get().is_some() && !ANIMATE.get() {
                fade(hwnd);
            }
        }
        WM_ACTIVATE if wp.0 as u16 == WA_INACTIVE as u16 => {
            if !clicked_button(hwnd, HWND(lp.0 as _)) {
                dismiss();
            }
        }
        WM_DESTROY => {
            super::super::frame_clock::cancel(hwnd, FADE);
            drop(BORDER.take());
            OPACITY.set(None);
            CLOSING.set(false);
            if HWND_PANEL.get() == hwnd {
                HWND_PANEL.take();
                drop(CONTROLLER.take());
                if let Ok(owner) = unsafe { GetWindow(hwnd, GW_OWNER) } {
                    super::super::chrome::update(owner, |state| state.downloads_open = false);
                }
            }
        }
        WM_SIZE | WM_MOVE => {
            if HWND_PANEL.get() == hwnd && message == WM_SIZE && wp.0 != SIZE_MINIMIZED as usize {
                refresh_edge();
            }
            if message == WM_MOVE
                && HWND_PANEL.get() == hwnd
                && unsafe { IsWindowVisible(hwnd) }.as_bool()
            {
                sync_edge(hwnd);
            }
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
            ANCHOR.set(rect);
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
