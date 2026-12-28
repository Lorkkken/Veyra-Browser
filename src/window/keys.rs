use super::{address, chrome::UI, execute, pages, show_error};
use crate::navigation::Command;
use windows::{
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::Result,
};
pub const ACTION: u32 = WM_APP + 1;

fn action(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<usize> {
    Some(match (ctrl, alt, key) {
        (true, false, 0x54) if shift => 2,
        (true, false, 0x54) => 1,
        (true, false, 0x57 | 0x73) => 3,
        (true, false, 9) if shift => 5,
        (true, false, 9) => 4,
        (true, false, 0x4C) | (false, true, 0x44) | (false, false, 0x75) => 6,
        (true, false, 0x52) | (false, false, 0x74) => 7,
        (false, true, 0x25) => 8,
        (false, true, 0x27) => 9,
        (false, true, 0x24) => 10,
        (true, false, 0x31..=0x39) => 11 + (key - 0x31) as usize,
        (true, false, 0x44) if !shift => 21,
        (true, false, 0x42) if shift => 22,
        (true, false, 0x4A) => 20,
        (true, false, 0x48) if !shift => 23,
        _ => return None,
    })
}
// AcceleratorKeyPressed is synchronous. Dispatch COM work after returning.
pub fn post(hwnd: HWND, key: u32) -> bool {
    let held = |v: VIRTUAL_KEY| unsafe { GetKeyState(v.0 as i32) < 0 };
    let Some(id) = action(key, held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU)) else {
        return false;
    };
    unsafe { PostMessageW(Some(hwnd), ACTION, WPARAM(id), LPARAM(0)).is_ok() }
}
pub fn filter(hwnd: HWND, msg: &MSG) -> bool {
    if super::popup::owns(msg.hwnd) {
        return false;
    }
    if !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return false;
    }
    if address::editing() {
        match address::key(hwnd, msg.wParam.0, unsafe {
            GetKeyState(VK_SHIFT.0 as i32) < 0
        }) {
            Ok(true) => return true,
            Err(e) => {
                show_error(&e);
                return true;
            }
            _ => {}
        }
    }
    if address::editing() && matches!(msg.wParam.0, 13 | 27) {
        if let Err(e) = address::finish(hwnd, msg.wParam.0 == 13) {
            show_error(&e);
        }
        return true;
    }
    if msg.wParam.0 == 27 && super::download_ui::is_panel(msg.hwnd) {
        super::download_ui::dismiss();
        return true;
    }
    post(hwnd, msg.wParam.0 as u32)
}
pub fn run(hwnd: HWND, choice: usize) -> Result<()> {
    let (index, n, back, forward) = UI.with_borrow(|s| {
        (
            s.tabs.active,
            s.tabs.pages.len(),
            s.enabled(crate::ui::layout::Button::Back),
            s.enabled(crate::ui::layout::Button::Forward),
        )
    });
    if n == 0 {
        return Ok(());
    }
    match choice {
        1 => pages::new_tab(hwnd),
        2 => pages::restore(hwnd),
        3 => pages::close(hwnd, index),
        4 => pages::select(hwnd, (index + 1) % n),
        5 => pages::select(hwnd, (index + n - 1) % n),
        6 => address::edit(hwnd),
        7 => execute(Command::Reload),
        8 if back => execute(Command::Back),
        9 if forward => execute(Command::Forward),
        10 => execute(Command::Home),
        11..=18 => pages::select(hwnd, choice - 11),
        19 => pages::select(hwnd, n - 1),
        21 if UI.with_borrow(|s| s.enabled(crate::ui::layout::Button::Star)) => {
            super::preferences::star(hwnd)
        }
        22 => super::preferences::toggle_bar(hwnd),
        20 => super::download_ui::open_page(hwnd),
        23 => pages::open(hwnd, usize::MAX, crate::settings::VISITS.into()),
        _ => Ok(()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_distinguish_shift_and_altgr() {
        assert_eq!(action(0x44, true, false, false), Some(21));
        assert_eq!(action(0x42, true, true, false), Some(22));
        assert_eq!(action(0x42, true, false, false), None);
        assert_eq!(action(0x54, true, false, false), Some(1));
        assert_eq!(action(0x54, true, true, false), Some(2));
        assert_eq!(action(0x54, true, false, true), None);
    }
}
