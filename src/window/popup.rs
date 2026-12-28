//! Owned, keyboard-accessible native menus. No additional WebView or nested pump.
mod actions;
use super::{chrome, content, frame};
use crate::ui::menu::{Action, Row};
use crate::{
    animation,
    theme::{metrics::*, radius},
    ui::layout::pixels,
};
pub use actions::{bookmarks, folder, main_menu, overflow, tab, tabs};
use std::{
    cell::{Cell, RefCell},
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{Error, Result, w},
};

struct Menu {
    owner: HWND,
    rows: Vec<Row>,
    corner: f32,
    hot: Option<usize>,
    pressed: Option<usize>,
    first: usize,
    count: usize,
    anchor: POINT,
    start: Instant,
    closing: bool,
    alpha: f32,
    from: f32,
    animate: bool,
}
impl Menu {
    fn hit(&self, p: POINT, dpi: u32) -> Option<usize> {
        let scale = dpi as f32 / BASE_DPI;
        let y = p.y as f32 / scale - MENU_PAD;
        let index = (y / MENU_ROW) as usize;
        let x = p.x as f32 / scale;
        if !(MENU_PAD..MENU_WIDTH - MENU_PAD).contains(&x) || y < 0. || index >= self.count {
            return None;
        }
        let i = self.first + index;
        self.rows[i].enabled.then_some(i)
    }
    fn step(&mut self, down: bool) {
        let n = self.rows.len();
        let mut i = self.hot.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if self.rows[i].enabled {
                self.first = self.first.clamp((i + 1).saturating_sub(self.count), i);
                self.hot = Some(i);
                break;
            }
        }
    }
}
thread_local! {
    static MENU:RefCell<Option<Menu>>=const{RefCell::new(None)};
    static WINDOW:Cell<HWND>=Cell::default();
    static REGISTERED:Cell<bool>=const{Cell::new(false)};
}
pub fn owns(hwnd: HWND) -> bool {
    !hwnd.is_invalid() && WINDOW.get() == hwnd
}
pub fn refresh() {
    let hwnd = WINDOW.get();
    if owns(hwnd) {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}
pub fn close() {
    let hwnd = WINDOW.get();
    if owns(hwnd) {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
pub fn suggestions(owner: HWND, values: &[String]) -> Result<()> {
    let rows = values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            Row::new(
                value,
                crate::ui::symbols::Icon::Search,
                Action::Suggestion(i),
            )
        })
        .collect();
    show(owner, rows, false)
}
pub fn suggesting() -> bool {
    MENU.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|m| matches!(m.rows[0].action, Action::Suggestion(_)))
    })
}
pub fn selected() -> Option<usize> {
    MENU.with_borrow(|slot| slot.as_ref()?.hot)
}
pub fn step(down: bool) {
    MENU.with_borrow_mut(|slot| {
        if let Some(m) = slot {
            m.step(down)
        }
    });
    tick(WINDOW.get());
}
fn show(owner: HWND, rows: Vec<Row>, main: bool) -> Result<()> {
    show_at(owner, rows, main, None)
}
fn show_at(owner: HWND, rows: Vec<Row>, main: bool, folder: Option<usize>) -> Result<()> {
    close();
    if rows.is_empty() {
        return Ok(());
    }
    let suggest = matches!(rows[0].action, Action::Suggestion(_));
    let dpi = frame::dpi(owner);
    let px = |v| pixels(v, dpi);
    let width = px(MENU_WIDTH);
    let mut anchor = POINT::default();
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = w!("VeyraPopup");
        if !REGISTERED.get() {
            let wc = WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(proc),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
            REGISTERED.set(true)
        }
        if let Some(i) = folder {
            let layout = chrome::layout(owner);
            let bounds = layout
                .bar
                .iter()
                .find(|(b, _)| *b == crate::ui::layout::Button::Folder(i))
                .or_else(|| {
                    layout
                        .bar
                        .iter()
                        .find(|(b, _)| *b == crate::ui::layout::Button::Overflow)
                });
            if let Some((_, r)) = bounds {
                anchor.x = px(r.left);
                anchor.y = px(r.bottom);
                let _ = ClientToScreen(owner, &mut anchor);
            } else {
                GetCursorPos(&mut anchor)?;
            }
        } else if suggest {
            anchor.x = px(chrome::layout(owner).address.left);
            anchor.y = px(HEADER);
            let _ = ClientToScreen(owner, &mut anchor);
        } else if main {
            anchor.x = frame::client(owner).right - px(EDGE) - width;
            anchor.y = px(HEADER);
            let _ = ClientToScreen(owner, &mut anchor);
        } else {
            GetCursorPos(&mut anchor)?;
        }
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(
            MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        )
        .ok()?;
        let mut work = monitor.rcWork;
        if folder.is_some() {
            let mut client = frame::client(owner);
            let mut origin = POINT::default();
            let _ = ClientToScreen(owner, &mut origin);
            client.right += origin.x;
            client.bottom += origin.y;
            work.left = work.left.max(origin.x);
            work.right = work.right.min(client.right);
            work.bottom = work.bottom.min(client.bottom);
            let one = px(2. * MENU_PAD + MENU_ROW);
            work.top = work.top.max(anchor.y.min(work.bottom - one));
            work.bottom = work.bottom.min(work.top + px(400.));
        }
        let count = rows.len().min(
            (((work.bottom - work.top) as f32 * BASE_DPI / dpi as f32 - 2. * MENU_PAD) / MENU_ROW)
                .max(1.) as usize,
        );
        let height = px(2. * MENU_PAD + MENU_ROW * count as f32);
        anchor.x = anchor
            .x
            .clamp(work.left, (work.right - width).max(work.left));
        anchor.y = anchor
            .y
            .clamp(work.top, (work.bottom - height).max(work.top));
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_TOOLWINDOW
                | if suggest {
                    WS_EX_NOACTIVATE
                } else {
                    WINDOW_EX_STYLE::default()
                },
            class,
            w!("Меню"),
            WS_POPUP,
            anchor.x,
            anchor.y,
            width,
            height,
            Some(owner),
            None,
            Some(instance),
            None,
        )?;
        let corner = if folder.is_some()
            || rows.iter().all(|r| {
                matches!(
                    r.action,
                    Action::Visit(_) | Action::Group(_) | Action::Library
                )
            }) {
            radius::PANEL
        } else {
            radius::MENU
        };
        if let Err(e) = content::round(hwnd, width, height, corner, dpi) {
            let _ = DestroyWindow(hwnd);
            return Err(e);
        }
        WINDOW.set(hwnd);
        MENU.set(Some(Menu {
            owner,
            rows,
            corner,
            hot: None,
            pressed: None,
            first: 0,
            count,
            anchor,
            start: Instant::now(),
            closing: false,
            alpha: 0.,
            from: 0.,
            animate: animation::enabled(),
        }));
        chrome::update(owner, |s| {
            s.menu_open = main;
            s.hovered = None;
        });
        tick(hwnd);
        let _ = ShowWindow(hwnd, if suggest { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let _ = UpdateWindow(hwnd);
    }
    Ok(())
}
fn dismiss() {
    let start = MENU.with_borrow_mut(|m| {
        let Some(m) = m else { return false };
        if m.closing {
            return false;
        }
        m.closing = true;
        m.start = Instant::now();
        m.from = m.alpha;
        true
    });
    if start {
        tick(WINDOW.get());
    }
}
fn tick(hwnd: HWND) {
    let Some((alpha, closing, running, pos)) = MENU.with_borrow_mut(|menu| {
        let m = menu.as_mut()?;
        let now = Instant::now();
        let ms = if m.closing {
            animation::POPUP_CLOSE
        } else {
            animation::POPUP_OPEN
        };
        let t = if m.animate {
            now.duration_since(m.start).as_secs_f32() * 1000. / ms as f32
        } else {
            1.
        };
        m.alpha = if m.closing {
            m.from * (1. - animation::curve_at(t, animation::ACCEL))
        } else {
            animation::curve_at(t, animation::DECEL)
        };
        let mut running = t < 1.;
        for (i, row) in m.rows.iter_mut().enumerate().skip(m.first).take(m.count) {
            let hot = m.hot == Some(i);
            running |= row.hover.advance(
                now,
                hot as u8 as f32,
                if m.animate { animation::SHORT } else { 0 },
            );
            running |= row.press.advance(
                now,
                (hot && m.pressed == Some(i)) as u8 as f32,
                if m.animate { animation::PRESS } else { 0 },
            );
        }
        Some((m.alpha, m.closing, running, m.anchor))
    }) else {
        return;
    };
    if closing && alpha <= 0. {
        close();
        return;
    }
    unsafe {
        let _ =
            SetLayeredWindowAttributes(hwnd, COLORREF(0), (alpha * 255.).round() as u8, LWA_ALPHA);
        let _ = SetWindowPos(
            hwnd,
            None,
            pos.x,
            pos.y - pixels(animation::POPUP_OFFSET * (1. - alpha), frame::dpi(hwnd)),
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = InvalidateRect(Some(hwnd), None, false);
        if running {
            if !super::frame_clock::request(hwnd, 1) {
                MENU.with_borrow_mut(|m| {
                    if let Some(m) = m {
                        m.animate = false;
                    }
                });
                tick(hwnd)
            }
        } else {
            super::frame_clock::cancel(hwnd, 1);
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !owns(hwnd) {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    match msg {
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let area = frame::client(hwnd);
            let dpi = frame::dpi(hwnd);
            MENU.with_borrow(|slot| {
                if let Some(m) = slot
                    && let Err(e) = chrome::popup_paint(
                        dc,
                        area,
                        dpi,
                        &m.rows[m.first..m.first + m.count],
                        m.corner,
                    )
                {
                    super::report(m.owner, e)
                }
            });
            let _ = EndPaint(hwnd, &ps);
        },
        WM_DESTROY => {
            super::frame_clock::cancel(hwnd, 1);
            WINDOW.take();
            if let Some(m) = MENU.take() {
                chrome::update(m.owner, |s| s.menu_open = false);
            }
        }
        WM_TIMER => {
            super::frame_clock::cancel(hwnd, 1);
            tick(hwnd);
        }
        WM_ACTIVATE if wp.0 as u16 == WA_INACTIVE as u16 => dismiss(),
        WM_DPICHANGED | WM_CLOSE => close(),
        WM_KEYDOWN if wp.0 == 27 => dismiss(),
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
        | WM_MBUTTONUP | WM_KEYDOWN | WM_MOUSEWHEEL => {
            let dpi = frame::dpi(hwnd);
            let mut redraw = false;
            let chosen = MENU.with_borrow_mut(|slot| {
                let m = slot.as_mut()?;
                if m.closing {
                    return None;
                }
                let old = (m.hot, m.pressed, m.first);
                let mut choose = false;
                match msg {
                    WM_KEYDOWN => match wp.0 {
                        38 => m.step(false),
                        40 => m.step(true),
                        13 | 32 => choose = true,
                        _ => {}
                    },
                    WM_MOUSELEAVE => {
                        m.hot = None;
                        m.pressed = None;
                    }
                    WM_MOUSEWHEEL => {
                        m.hot = None;
                        m.first = if (wp.0 >> 16) as i16 > 0 {
                            m.first.saturating_sub(3)
                        } else {
                            (m.first + 3).min(m.rows.len() - m.count)
                        };
                    }
                    _ => {
                        m.hot = m.hit(frame::point(lp), dpi);
                        match msg {
                            WM_LBUTTONDOWN => m.pressed = m.hot,
                            WM_LBUTTONUP => choose = m.hot == m.pressed.take(),
                            WM_MBUTTONUP | WM_RBUTTONUP => {
                                choose = m
                                    .hot
                                    .is_some_and(|i| matches!(m.rows[i].action, Action::Visit(_)))
                            }
                            _ => {}
                        }
                    }
                }
                redraw = old != (m.hot, m.pressed, m.first);
                if choose {
                    Some((m.owner, m.rows[m.hot?].action))
                } else {
                    None
                }
            });
            if msg == WM_MOUSEMOVE && redraw {
                unsafe {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        ..Default::default()
                    });
                }
            }
            if let Some((owner, action)) = chosen {
                dismiss();
                unsafe {
                    let _ = SetForegroundWindow(owner);
                }
                if let Err(e) = action.run(owner, msg == WM_MBUTTONUP, msg == WM_RBUTTONUP) {
                    super::report(owner, e)
                }
            } else if redraw {
                tick(hwnd);
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

#[cfg(test)]
pub(crate) fn test_folder(owner: HWND, empty: bool) -> Result<()> {
    let index = crate::settings::read(|p| p.groups.iter().position(|g| g == "QA").unwrap());
    let layout = chrome::layout(owner);
    let r = layout
        .bar
        .iter()
        .find(|(b, _)| *b == crate::ui::layout::Button::Folder(index))
        .unwrap()
        .1;
    let x = ((r.left + r.right) * 0.5 * layout.scale) as isize;
    let y = ((r.top + r.bottom) * 0.5 * layout.scale) as isize;
    for msg in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
        chrome::mouse(owner, msg, LPARAM((y << 16) | x))?;
    }
    MENU.with_borrow(|slot| {
        let menu = slot.as_ref().unwrap();
        assert_eq!(menu.rows.len(), 1);
        assert_eq!(
            String::from_utf16_lossy(&menu.rows[0].text),
            if empty {
                "Нет закладок"
            } else {
                "Redirect"
            }
        );
        assert_eq!(menu.rows[0].enabled, !empty);
    });
    let keys: &[usize] = if empty { &[27] } else { &[40, 13] };
    for key in keys {
        unsafe {
            PostMessageW(Some(WINDOW.get()), WM_KEYDOWN, WPARAM(*key), LPARAM(0))?;
        }
    }
    Ok(())
}
