use std::cell::{Cell, RefCell};
use windows::{
    Win32::{
        Foundation::{D2DERR_RECREATE_TARGET, HWND, LPARAM, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT},
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::Result,
};

use super::{execute, frame};
use crate::{
    navigation::Command,
    theme::Mode,
    ui::{
        Renderer, State,
        layout::{Button, Layout},
    },
};

thread_local! {
    pub(super) static UI: RefCell<State> = RefCell::new(State::default());
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
    static TAB_GRAB: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

pub fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), Some(&frame::header(hwnd)), false);
    }
}

pub fn update(hwnd: HWND, f: impl FnOnce(&mut State)) {
    UI.with_borrow_mut(f);
    invalidate(hwnd);
}

pub fn theme(hwnd: HWND, mode: Mode) {
    let scheme = mode.resolve();
    update(hwnd, |s| {
        s.mode = mode;
        s.scheme = scheme;
    });
    super::content::invalidate(hwnd);
    if super::pages::views().is_empty() {
        return;
    }
    super::pages::update_theme(scheme);
    super::preferences::refresh();
    super::download_ui::publish();
    super::download_ui::refresh_theme();
    super::popup::refresh();
}

pub fn system_changed(hwnd: HWND) {
    RENDERER.with_borrow_mut(|r| {
        if let Some(r) = r {
            r.preferences_changed()
        }
    });
    invalidate(hwnd);
    if UI.with_borrow(|s| s.mode) == Mode::System {
        theme(hwnd, Mode::System);
    }
}

pub fn measure(hwnd: HWND) -> Result<()> {
    let bar = RENDERER.with_borrow_mut(|r| -> Result<_> {
        if r.is_none() {
            *r = Some(Renderer::new(UI.with_borrow(|s| s.scheme))?);
        }
        Ok(r.as_ref().unwrap().measure_bar())
    })?;
    let height_changed = UI.with_borrow_mut(|state| {
        let visible = state.bookmarks_visible();
        state.bar = bar;
        visible != state.bookmarks_visible()
    });
    if height_changed {
        super::layout(hwnd);
    } else {
        invalidate(hwnd);
    }
    Ok(())
}
pub fn popup_paint(
    dc: windows::Win32::Graphics::Gdi::HDC,
    area: windows::Win32::Foundation::RECT,
    dpi: u32,
    rows: &[crate::ui::menu::Row],
    corner: f32,
) -> Result<()> {
    RENDERER.with_borrow_mut(|r| {
        if let Some(renderer) = r {
            renderer.popup(dc, area, dpi, rows, corner, UI.with_borrow(|s| s.scheme))?;
        }
        Ok(())
    })
}
pub fn release() {
    drop(RENDERER.take());
}
pub fn close_tab(page: crate::ui::Page) {
    RENDERER.with_borrow_mut(|renderer| {
        if let Some(renderer) = renderer {
            renderer.close_tab(page);
        }
    });
}

pub const MOTION_TIMER: usize = 72;

pub fn paint(hwnd: HWND) -> Result<()> {
    let mut paint = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    let area = frame::header(hwnd);
    if paint.rcPaint.bottom > area.bottom {
        let mut exposed = paint.rcPaint;
        exposed.top = exposed.top.max(area.bottom);
        super::content::paint(
            dc,
            &exposed,
            UI.with_borrow(|s| s.scheme.palette().background),
        );
    }
    let dpi = frame::dpi(hwnd);
    let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
    let mut address_colors = None;
    let result: Result<()> = RENDERER.with_borrow_mut(|renderer| {
        if area.right <= 0 || area.bottom <= 0 || paint.rcPaint.top >= area.bottom {
            return Ok(());
        }
        if renderer.is_none() {
            *renderer = Some(Renderer::new(UI.with_borrow(|s| s.scheme))?);
        }
        if let Some(renderer) = renderer {
            UI.with_borrow(|state| renderer.paint(dc, area, dpi, state, maximized))?;
            if UI.with_borrow(|state| state.editing) {
                address_colors = Some(renderer.address_colors());
            }
            if renderer.running() {
                if !super::frame_clock::request(hwnd, MOTION_TIMER) {
                    renderer.finish_motion();
                    invalidate(hwnd);
                }
            } else {
                super::frame_clock::cancel(hwnd, MOTION_TIMER);
            }
        }
        Ok(())
    });
    unsafe {
        let _ = EndPaint(hwnd, &paint);
    }
    if let Some((text, background)) = address_colors {
        super::address::sync_colors(text, background);
    }
    match result {
        Err(error) if error.code() == D2DERR_RECREATE_TARGET => {
            release();
            invalidate(hwnd);
            Ok(())
        }
        other => other,
    }
}

pub fn layout(hwnd: HWND) -> Layout {
    let width = frame::client(hwnd).right;
    let dpi = frame::dpi(hwnd);
    UI.with_borrow(|s| s.layout(width, dpi))
}
pub fn hit(layout: &Layout, x: i32, y: i32) -> Option<Button> {
    RENDERER
        .try_with(|renderer| {
            UI.with(|state| {
                if let Ok(renderer) = renderer.try_borrow()
                    && let Some(renderer) = renderer.as_ref()
                    && let Ok(state) = state.try_borrow()
                {
                    return renderer.hit(layout, &state, x, y);
                }
                layout.hit(x, y)
            })
        })
        .unwrap_or(None)
}

pub fn mouse(hwnd: HWND, msg: u32, lp: LPARAM) -> Result<()> {
    let layout = layout(hwnd);
    let pt = frame::point(lp);
    let hit = if msg == WM_MOUSELEAVE || msg == WM_CAPTURECHANGED {
        None
    } else {
        hit(&layout, pt.x, pt.y).filter(|&b| UI.with_borrow(|s| s.enabled(b)))
    };
    let (hovered, pressed) = UI.with_borrow(|s| (s.hovered, s.pressed));
    let tab = match hit {
        Some(Button::Tab(i) | Button::TabClose(i)) => Some(i),
        _ => None,
    };
    let x = pt.x as f32 / layout.scale;
    if msg == WM_MOUSEMOVE
        && let Some((start, offset)) = TAB_GRAB.get()
        && ((x - start).abs() >= crate::theme::metrics::GAP
            || UI.with_borrow(|s| s.drag_x.is_some()))
    {
        let left = x - offset;
        let width = layout.tab.right - layout.tab.left;
        let target = layout.index(((left + width / 2.) * layout.scale) as i32);
        update(hwnd, |s| {
            s.drag_x = Some(left);
            s.tabs.drag(target);
        });
        super::session::schedule(hwnd);
    }
    if msg == WM_LBUTTONDOWN && hit != Some(Button::Downloads) {
        super::download_ui::dismiss();
    }
    if msg == WM_LBUTTONDOWN && hit != Some(Button::Address) {
        super::address::hide();
    }
    match msg {
        WM_RBUTTONUP if tab.is_some() => super::popup::tab(hwnd, tab.unwrap())?,
        WM_RBUTTONUP
            if matches!(
                hit,
                Some(
                    Button::Mark(_)
                        | Button::Folder(_)
                        | Button::Bar
                        | Button::Overflow
                        | Button::Star
                )
            ) =>
        {
            super::popup::bookmarks(hwnd, hit)?
        }
        WM_MBUTTONUP if matches!(hit, Some(Button::Mark(_))) => {
            if let Some(Button::Mark(i)) = hit {
                super::preferences::open_mark(hwnd, i, true)?;
            }
        }
        WM_MBUTTONUP if tab.is_some() => super::pages::close(hwnd, tab.unwrap())?,

        WM_MOUSEMOVE if hovered != hit => {
            if hit.is_some() && hovered.is_none() {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    ..Default::default()
                };
                unsafe {
                    TrackMouseEvent(&mut track)?;
                }
            }
            update(hwnd, |s| s.hovered = hit);
        }
        WM_MOUSELEAVE if hovered.is_some() => update(hwnd, |s| s.hovered = None),
        WM_LBUTTONDOWN if hit.is_some() => {
            unsafe {
                let _ = SetCapture(hwnd);
            }
            update(hwnd, |s| s.pressed = hit);
            if let Some(Button::Tab(index)) = hit {
                TAB_GRAB.set(Some((x, x - layout.tab_rect(index).left)));
                super::pages::select(hwnd, index)?;
            }
        }
        WM_CAPTURECHANGED if pressed.is_some() => {
            TAB_GRAB.set(None);
            update(hwnd, |s| {
                s.pressed = None;
                s.drag_x = None;
            });
        }
        WM_LBUTTONUP if pressed.is_some() => {
            TAB_GRAB.set(None);
            update(hwnd, |s| {
                s.pressed = None;
                s.drag_x = None;
            });
            unsafe {
                if GetCapture() == hwnd {
                    ReleaseCapture()?;
                }
            }
            if let Some(Button::Mark(from)) = pressed
                && hit != pressed
            {
                super::preferences::drop_mark(hwnd, from, hit)?;
            } else if let Some(button) = hit
                && hit == pressed
            {
                if let Button::TabClose(index) = button {
                    super::pages::close(hwnd, index)?;
                } else {
                    activate(hwnd, button)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn activate(hwnd: HWND, button: Button) -> Result<()> {
    use Button::*;
    if button != Address {
        super::address::hide();
    }
    match button {
        Address => super::address::edit(hwnd),
        Star => super::preferences::star(hwnd),
        Mark(i) => super::preferences::open_mark(hwnd, i, false),
        Folder(i) => super::popup::folder(hwnd, i),
        Overflow => super::popup::overflow(hwnd),
        TabList => super::popup::tabs(hwnd),
        Extensions => super::pages::open(hwnd, usize::MAX, crate::settings::EXTENSIONS.into()),
        Privacy => super::pages::open(hwnd, usize::MAX, crate::settings::PRIVACY.into()),
        Downloads => super::download_ui::toggle(hwnd),
        Update => super::preferences::updates(hwnd),
        SetDefault => super::default_prompt::open(hwnd),
        Never => super::default_prompt::enable(hwnd, false),
        NotNow => {
            super::default_prompt::later(hwnd);
            Ok(())
        }
        NewTab => super::pages::new_tab(hwnd),
        Back => execute(Command::Back),
        Forward => execute(Command::Forward),
        Reload => execute(
            if UI.with_borrow(|s| s.tabs.current().is_some_and(|p| p.loading.is_some())) {
                Command::Stop
            } else {
                Command::Reload
            },
        ),
        Menu => super::popup::main_menu(hwnd),
        Minimize | Maximize | Close => unsafe {
            let action = match button {
                Minimize => SC_MINIMIZE,
                Close => SC_CLOSE,
                _ if IsZoomed(hwnd).as_bool() => SC_RESTORE,
                _ => SC_MAXIMIZE,
            };
            PostMessageW(
                Some(hwnd),
                WM_SYSCOMMAND,
                WPARAM(action as usize),
                LPARAM(0),
            )
        },
        _ => Ok(()),
    }
}

pub fn maximize_hover(hwnd: HWND, over: bool) {
    let current = UI.with_borrow(|s| s.hovered);
    if over && current != Some(Button::Maximize) {
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE | TME_NONCLIENT,
            hwndTrack: hwnd,
            ..Default::default()
        };
        unsafe {
            let _ = TrackMouseEvent(&mut track);
        }
        update(hwnd, |s| s.hovered = Some(Button::Maximize));
    } else if !over && current == Some(Button::Maximize) {
        update(hwnd, |s| s.hovered = None);
    }
}
