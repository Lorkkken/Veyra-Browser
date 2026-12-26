use std::cell::RefCell;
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
    let dark = mode.is_dark();
    update(hwnd, |s| {
        s.mode = mode;
        s.dark = dark;
    });
    super::content::invalidate(hwnd);
    if super::pages::views().is_empty() {
        return;
    }
    super::pages::update_theme(dark);
    super::preferences::refresh();
    super::download_ui::notice(hwnd);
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
            *r = Some(Renderer::new(UI.with_borrow(|s| s.dark))?);
        }
        Ok(r.as_ref().unwrap().measure_bar())
    })?;
    update(hwnd, |s| s.bar = bar);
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
            renderer.popup(dc, area, dpi, rows, corner, UI.with_borrow(|s| s.dark))?;
        }
        Ok(())
    })
}
pub fn release() {
    drop(RENDERER.take());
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
            UI.with_borrow(|s| crate::theme::palette(s.dark).background),
        );
    }
    let dpi = frame::dpi(hwnd);
    let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
    let result: Result<()> = RENDERER.with_borrow_mut(|renderer| {
        if area.right <= 0 || area.bottom <= 0 || paint.rcPaint.top >= area.bottom {
            return Ok(());
        }
        if renderer.is_none() {
            *renderer = Some(Renderer::new(UI.with_borrow(|s| s.dark))?);
        }
        if let Some(renderer) = renderer {
            UI.with_borrow(|state| renderer.paint(dc, area, dpi, state, maximized))?;
            unsafe {
                if renderer.running() {
                    if SetTimer(Some(hwnd), MOTION_TIMER, crate::animation::FRAME, None) == 0 {
                        renderer.finish_motion();
                        invalidate(hwnd);
                    }
                } else {
                    let _ = KillTimer(Some(hwnd), MOTION_TIMER);
                }
            }
        }
        Ok(())
    });
    unsafe {
        let _ = EndPaint(hwnd, &paint);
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
pub fn mouse(hwnd: HWND, msg: u32, lp: LPARAM) -> Result<()> {
    let layout = layout(hwnd);
    let hit = if msg == WM_MOUSELEAVE || msg == WM_CAPTURECHANGED {
        None
    } else {
        let pt = frame::point(lp);
        layout
            .hit(pt.x, pt.y)
            .filter(|&b| UI.with_borrow(|s| s.enabled(b)))
    };
    let (hovered, pressed) = UI.with_borrow(|s| (s.hovered, s.pressed));
    let index = layout.index(frame::point(lp).x);
    let on_tab = matches!(hit, Some(Button::Tab(_) | Button::TabClose(_)));
    if msg == WM_MOUSEMOVE
        && matches!(pressed, Some(Button::Tab(_)))
        && on_tab
        && UI.with_borrow(|s| s.tabs.active != index)
    {
        update(hwnd, |s| s.tabs.drag(index));
    }
    if msg == WM_LBUTTONDOWN && hit != Some(Button::Address) {
        super::address::hide();
    }
    match msg {
        WM_RBUTTONUP if on_tab => super::popup::tab(hwnd, index)?,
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
        WM_MBUTTONUP if on_tab => super::pages::close(hwnd, index)?,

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
            if matches!(hit, Some(Button::Tab(_))) {
                super::pages::select(hwnd, index)?;
            }
        }
        WM_CAPTURECHANGED if pressed.is_some() => update(hwnd, |s| s.pressed = None),
        WM_LBUTTONUP if pressed.is_some() => {
            update(hwnd, |s| s.pressed = None);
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
                if matches!(button, Button::TabClose(_)) {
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
        Downloads => super::download_ui::toggle(hwnd),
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
