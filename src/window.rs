mod address;
mod chrome;
mod content;
mod default_prompt;
pub(crate) mod download_ui;
mod frame;
mod frame_clock;
mod importer_ui;
mod keys;
mod pages;
mod popup;
#[cfg(test)]
pub(crate) use popup::test_folder;
#[cfg(test)]
pub(crate) fn test_transfer(hwnd: HWND, start: bool) -> Result<()> {
    chrome::UI.with_borrow(|s| {
        assert!(s.download_started.is_some());
        assert!(s.download_progress.is_some());
        assert!(!s.downloads_open);
    });
    if start {
        pages::open(
            hwnd,
            usize::MAX,
            format!("{}/file", std::env::var("VEYRA_FIXTURE").unwrap()),
        )?;
        pages::select(hwnd, 0)?;
    } else {
        assert_eq!(
            pages::active(),
            chrome::UI.with_borrow(|s| Some(s.tabs.pages[0].id))
        );
        pages::close(hwnd, 1)?;
    }
    Ok(())
}
#[cfg(test)]
pub(crate) fn test_notice(hwnd: HWND, msg: &str) -> Result<()> {
    let layout = chrome::layout(hwnd);
    let button = |b| {
        layout
            .notices
            .iter()
            .find(|(kind, _)| *kind == b)
            .map(|(_, r)| *r)
    };
    use crate::ui::layout::Button;
    match msg {
        "test:notice-on" | "test:notice-off" => {
            assert_eq!(button(Button::Update).is_some(), msg.ends_with("on"))
        }
        "test:prompt-off" => assert!(button(Button::Never).is_none()),
        "test:never" => {
            if let Some(b) = button(Button::Never) {
                let x = ((b.left + b.right) * 0.5 * layout.scale) as isize;
                let y = ((b.top + b.bottom) * 0.5 * layout.scale) as isize;
                for msg in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
                    chrome::mouse(hwnd, msg, LPARAM((y << 16) | x))?;
                }
            } else {
                assert!(!crate::defaults::status().needs_prompt);
                default_prompt::enable(hwnd, false)?;
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
mod preferences;
pub(crate) mod session;
mod updater;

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
    let history = crate::downloads::flush_history();
    crate::settings::flush()?;
    history.map_err(|e| Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
    result?;
    updater::launch()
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
    frame_clock::start();
    let result = loop {
        match frame_clock::next_message(&mut msg) {
            Err(error) => break Err(error),
            Ok(false) => break FAILURE.take().map_or(Ok(()), Err),
            Ok(true) if !keys::filter(hwnd, &msg) => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
            Ok(true) => {}
        }
    };
    frame_clock::stop();
    result
}

fn fail(error: Error) {
    // Leave the callback before showing a modal dialog or closing the controller.
    FAILURE.set(Some(error));
    unsafe { PostQuitMessage(1) };
}

pub fn show_error(error: &Error) {
    #[cfg(test)]
    if std::env::var_os("VEYRA_UI_TEST_DIR").is_some() {
        eprintln!("window error {error}");
        unsafe { PostQuitMessage(1) };
        return;
    }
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
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => {
            chrome::maximize_hover(
                hwnd,
                msg == WM_NCMOUSEMOVE && wparam.0 == HTMAXBUTTON as usize,
            );
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONUP if wparam.0 == HTMAXBUTTON as usize => {
            let client_message = if msg == WM_NCLBUTTONDOWN {
                WM_LBUTTONDOWN
            } else {
                WM_LBUTTONUP
            };
            if let Err(error) =
                chrome::mouse(hwnd, client_message, frame::client_point(hwnd, lparam))
            {
                show_error(&error);
            }
        }
        WM_NCLBUTTONDOWN => {
            download_ui::dismiss();
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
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
        WM_DISPLAYCHANGE => frame_clock::display_changed(),
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
            frame_clock::native_loop(msg == WM_ENTERSIZEMOVE);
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
        importer_ui::DONE => {
            if let Err(e) = importer_ui::finish(hwnd) {
                report(hwnd, e)
            }
        }
        default_prompt::DONE => {
            if let Err(e) = default_prompt::complete(hwnd) {
                report(hwnd, e)
            }
        }
        WM_ACTIVATE if wparam.0 as u16 != WA_INACTIVE as u16 => {
            if let Err(e) = default_prompt::activated(hwnd) {
                report(hwnd, e)
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        updater::DONE => {
            if let Err(e) = updater::complete(hwnd) {
                report(hwnd, e)
            }
        }
        WM_TIMER if wparam.0 == preferences::HOME_TIMER => {
            if let Err(e) = preferences::commit_home(hwnd) {
                report(hwnd, e)
            }
        }
        WM_TIMER if wparam.0 == updater::TIMER => {
            if let Err(e) = updater::automatic(hwnd) {
                report(hwnd, e)
            }
        }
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
            frame_clock::cancel(hwnd, chrome::MOTION_TIMER);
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
        WM_TIMER if wparam.0 == address::TIMER => {
            if let Err(e) = address::suggest(hwnd) {
                report(hwnd, e)
            }
        }
        WM_COMMAND if wparam.0 >> 16 == EN_CHANGE as usize => address::changed(hwnd),
        WM_COMMAND if wparam.0 >> 16 == EN_KILLFOCUS as usize => address::hide(),
        WM_SIZE => {
            layout(hwnd);
            session::schedule(hwnd);
        }
        WM_TIMER if wparam.0 == session::TIMER => session::save(hwnd),
        WM_CLOSE | WM_QUERYENDSESSION | WM_ENDSESSION => {
            if let Err(e) = preferences::commit_home(hwnd) {
                report(hwnd, e)
            }
            session::save(hwnd);
            if msg == WM_ENDSESSION && wparam.0 != 0 {
                let _ = crate::settings::flush();
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN
        | WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Err(error) = chrome::mouse(hwnd, msg, lparam) {
                show_error(&error);
            }
        }
        WM_MOVE | WM_SETFOCUS => {
            if msg == WM_MOVE {
                session::schedule(hwnd);
                download_ui::reposition(hwnd);
            }
            if let Some(engine) = pages::engine() {
                let _ = if msg == WM_MOVE {
                    engine.moved()
                } else {
                    engine.focus()
                };
            }
        }
        WM_DESTROY => {
            frame_clock::cancel(hwnd, chrome::MOTION_TIMER);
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
    if let Err(e) = content::layout(hwnd).and_then(|_| address::relayout(hwnd)) {
        fail(e);
        return;
    }
    chrome::invalidate(hwnd);
    download_ui::reposition(hwnd);
    if let Some(engine) = pages::engine()
        && let Err(error) = resize(hwnd, &engine)
    {
        fail(error);
    }
}
