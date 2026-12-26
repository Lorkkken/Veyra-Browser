mod address;
mod chrome;
mod content;
mod download_ui;
mod frame;
mod keys;
mod pages;
mod popup;
mod preferences;

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::WM_MOUSELEAVE, HiDpi::GetDpiForSystem, WindowsAndMessaging::*},
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

use crate::{engine::Engine, navigation::Command};
use crate::{theme::metrics::*, ui::layout::pixels};

const CLASS: PCWSTR = w!("VeyraBrowserWindow");
const TITLE: PCWSTR = w!("Veyra Browser");

// One top-level window on the STA. Clone the Rc before any
// native call because COM or Win32 can synchronously re-enter the window proc.
thread_local! {
    static FAILURE: Cell<Option<Error>> = const { Cell::new(None) };
}

pub fn run(url: String) -> Result<()> {
    let hwnd = create()?;
    content::create(hwnd)?;
    crate::settings::writer_window(hwnd);

    let result =
        crate::engine::Environment::start(hwnd, move |env| pages::start(hwnd, env, url), fail)
            .and_then(|_| pump(hwnd));
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() {
            DestroyWindow(hwnd)?;
        }
    }
    crate::settings::flush()?;
    result
}

fn create() -> Result<HWND> {
    // All pointers passed to the registered procedure and class are static.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(window_proc),
            // Resource ID 1 is the multi-resolution group in packaging/veyra.rc.
            hIcon: LoadIconW(Some(instance), PCWSTR(std::ptr::without_provenance(1)))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let dpi = GetDpiForSystem();
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            pixels(WIDTH, dpi),
            pixels(HEIGHT, dpi),
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn pump(hwnd: HWND) -> Result<()> {
    let mut msg = MSG::default();
    unsafe {
        loop {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                -1 => return Err(Error::from_thread()),
                0 => return FAILURE.take().map_or(Ok(()), Err),
                _ => {
                    if keys::filter(hwnd, &msg) {
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

fn fail(error: Error) {
    // Leave the callback before showing a modal dialog or closing the controller.
    FAILURE.set(Some(error));
    unsafe { PostQuitMessage(1) };
}

pub fn show_error(error: &Error) {
    let text = HSTRING::from(error.to_string());
    unsafe {
        MessageBoxW(None, &text, TITLE, MB_OK | MB_ICONERROR);
    }
}

const REPORT: u32 = WM_APP + 3;
fn report(hwnd: HWND, error: Error) {
    FAILURE.set(Some(error));
    unsafe {
        let _ = PostMessageW(Some(hwnd), REPORT, WPARAM(0), LPARAM(0));
    }
}
fn execute(command: Command) -> Result<()> {
    if let Some(engine) = pages::engine() {
        engine.execute(command)?;
    }
    Ok(())
}

fn resize(hwnd: HWND, engine: &Engine) -> Result<()> {
    let rect = frame::client(content::host());
    let visible = chrome::UI.with_borrow(|s| s.tabs.current().is_some_and(|p| p.presentable))
        && rect.right > 0
        && rect.bottom > 0
        && !unsafe { IsIconic(hwnd) }.as_bool();
    engine.resize(rect, visible)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => return unsafe { frame::calculate(hwnd, wparam, lparam) },
        WM_NCHITTEST => return frame::hit_test(hwnd, lparam),
        WM_GETMINMAXINFO => {
            // Windows provides writable MINMAXINFO and a suggested RECT for the respective messages.
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let dpi = frame::dpi(hwnd);
            info.ptMinTrackSize.x = pixels(MIN_WIDTH, dpi);
            info.ptMinTrackSize.y = pixels(MIN_HEIGHT, dpi);
        }
        WM_DPICHANGED => unsafe {
            let r = *(lparam.0 as *const RECT);
            if let Err(error) = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) {
                fail(error);
            }
            layout(hwnd);
        },
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            chrome::system_changed(hwnd);
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            if let Err(error) = chrome::paint(hwnd) {
                fail(error);
            }
        }
        download_ui::PICK => {
            if let Err(error) = download_ui::pick(hwnd) {
                show_error(&error);
            }
        }
        download_ui::REFRESH => download_ui::schedule(hwnd),
        preferences::COMMAND => {
            if let Err(error) = preferences::run(hwnd) {
                show_error(&error);
            }
        }
        download_ui::COMMAND => {
            if let Err(error) = download_ui::run_command(hwnd) {
                show_error(&error);
            }
        }
        WM_TIMER if wparam.0 == preferences::TOAST => {
            unsafe {
                let _ = KillTimer(Some(hwnd), preferences::TOAST);
            }
            chrome::update(hwnd, |s| s.confirmation = false)
        }
        WM_TIMER if wparam.0 == chrome::MOTION_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), chrome::MOTION_TIMER);
            }
            chrome::invalidate(hwnd)
        }
        WM_TIMER if wparam.0 == download_ui::TIMER => download_ui::refresh(hwnd),
        crate::settings::WRITE_ERROR => show_error(&Error::new(
            windows::Win32::Foundation::E_FAIL,
            "Failed to save Veyra preferences. Check storage and permissions.",
        )),
        REPORT => {
            if let Some(error) = FAILURE.take() {
                show_error(&error);
            }
        }
        pages::OPEN_LINK => {
            if let Err(error) = pages::link(hwnd) {
                show_error(&error);
            }
        }
        keys::ACTION => {
            if let Err(error) = keys::run(hwnd, wparam.0) {
                show_error(&error);
            }
        }
        WM_CTLCOLOREDIT => return address::color(wparam),
        WM_COMMAND if wparam.0 >> 16 == EN_KILLFOCUS as usize => address::hide(),
        WM_SIZE => layout(hwnd),
        WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN
        | WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Err(error) = chrome::mouse(hwnd, msg, lparam) {
                show_error(&error);
            }
        }
        WM_MOVE | WM_SETFOCUS => {
            if let Some(engine) = pages::engine() {
                let _ = if msg == WM_MOVE {
                    engine.moved()
                } else {
                    engine.focus()
                };
            }
        }
        WM_DESTROY => {
            popup::close();
            download_ui::shutdown(hwnd);
            pages::shutdown();
            address::release();
            chrome::release();
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn layout(hwnd: HWND) {
    address::hide();
    if let Err(e) = content::layout(hwnd) {
        fail(e);
        return;
    }
    chrome::invalidate(hwnd);
    if let Some(engine) = pages::engine()
        && let Err(error) = resize(hwnd, &engine)
    {
        fail(error);
    }
}
