//! Standalone installer. The build script embeds the locally built browser.
#![windows_subsystem = "windows"]

use std::{fs, io::Write, path::PathBuf, process::Command, time::SystemTime};

const BROWSER: &[u8] = include_bytes!(env!("VEYRA_SETUP_PAYLOAD"));

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        hwnd: *mut std::ffi::c_void,
        text: *const u16,
        title: *const u16,
        flags: u32,
    ) -> i32;
}

fn message(text: &str, error: bool) {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let text = wide(text);
    let title = wide("Veyra Browser");
    // Both strings are NUL-terminated and remain alive for the duration of the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            if error { 0x10 } else { 0x40 },
        );
    }
}

fn install() -> Result<(), String> {
    let time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let dir: PathBuf =
        std::env::temp_dir().join(format!("veyra-setup-{}-{time}", std::process::id()));
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let exe = dir.join("Veyra.exe");
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&exe)
            .map_err(|e| e.to_string())?;
        file.write_all(BROWSER).map_err(|e| e.to_string())?;
        drop(file);
        let status = Command::new(&exe)
            .arg("--install")
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Установка завершилась с кодом {status}"))
        }
    })();
    let _ = fs::remove_file(exe);
    let _ = fs::remove_dir(dir);
    result
}

fn main() {
    match install() {
        Ok(()) => message(
            "Veyra Browser установлен. Ярлык доступен в меню «Пуск».",
            false,
        ),
        Err(error) => message(
            &format!("Не удалось установить Veyra Browser.\n\n{error}"),
            true,
        ),
    }
}
