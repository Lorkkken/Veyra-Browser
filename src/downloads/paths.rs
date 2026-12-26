use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
};
use webview2_com::CoTaskMemPWSTR;
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, ERROR_CANCELLED, HWND},
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{Error, HSTRING, PCWSTR, Result, w},
};

fn valid_component(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    !matches!(
        stem.as_str(),
        "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) && !port.is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
}

pub fn local_path(path: &Path) -> bool {
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
        && matches!(parts.next(), Some(Component::RootDir))
        && parts.all(|part| matches!(part, Component::Normal(name) if valid_component(&name.to_string_lossy())))
}

pub fn folder(hwnd: HWND) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_DONTADDTORECENT,
        )?;
        match dialog.Show(Some(hwnd)) {
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            r => r?,
        }
        let path = PathBuf::from(webview2_com::take_pwstr(
            dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
        ));
        if !local_path(&path) {
            return Err(Error::new(E_ACCESSDENIED, "Select a local folder."));
        }
        Ok(Some(path))
    }
}
pub fn choose(hwnd: HWND, suggested: &Path) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_DONTADDTORECENT
                | FOS_NODEREFERENCELINKS,
        )?;
        dialog.SetTitle(w!("Save download"))?;
        let name = suggested
            .file_name()
            .filter(|name| valid_component(&name.to_string_lossy()));
        dialog.SetFileName(&name.map_or_else(|| HSTRING::from("download"), HSTRING::from))?;
        if let Some(path) = crate::settings::read(|p| p.folder.clone()).filter(|p| p.is_dir()) {
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            dialog.SetFolder(&item)?;
        } else if let Ok(folder) =
            SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None)
        {
            let buffer = CoTaskMemPWSTR::from(folder);
            if let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(*buffer.as_ref().as_pcwstr(), None)
            {
                let _ = dialog.SetDefaultFolder(&item);
            }
        }
        match dialog.Show(Some(hwnd)) {
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            result => result?,
        }
        let raw = CoTaskMemPWSTR::from(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?);
        let path = PathBuf::from(OsString::from_wide(raw.as_ref().as_pcwstr().as_wide()));
        validate_destination(&path)?;
        Ok(Some(path))
    }
}

fn validate_destination(path: &Path) -> Result<()> {
    if !local_path(path) || path.file_name().is_none() {
        return Err(Error::new(
            E_ACCESSDENIED,
            "Choose a file on a local drive.",
        ));
    }
    match std::fs::symlink_metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(Error::new(
            E_ACCESSDENIED,
            "Choose a new file name. Existing files are preserved.",
        )),
    }
}

pub fn can_open(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "txt"
                    | "log"
                    | "pdf"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "webp"
                    | "bmp"
                    | "mp3"
                    | "wav"
                    | "mp4"
                    | "mkv"
                    | "webm"
                    | "zip"
                    | "7z"
                    | "tar"
                    | "gz"
            )
        })
}

pub fn open(hwnd: HWND, path: &Path, folder: bool) -> Result<()> {
    if !local_path(path) {
        return Err(Error::new(
            E_ACCESSDENIED,
            "The download path is unavailable.",
        ));
    }
    let target = if folder {
        path.parent().filter(|parent| parent.is_dir())
    } else {
        Some(path).filter(|path| {
            can_open(path) && std::fs::symlink_metadata(path).is_ok_and(|info| info.is_file())
        })
    }
    .ok_or_else(|| {
        Error::new(
            E_ACCESSDENIED,
            "The downloaded item is unavailable. Use Open folder for other file types.",
        )
    })?;
    let status = unsafe {
        ShellExecuteW(
            Some(hwnd),
            w!("open"),
            &HSTRING::from(target.as_os_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if status.0 as isize <= 32 {
        return Err(Error::new(
            E_FAIL,
            "Windows could not open the downloaded item.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_paths_reject_special_names_and_non_local_targets() {
        assert!(local_path(Path::new(r"C:\Downloads\report.pdf")));
        for path in [
            r"C:\Downloads\report.txt:stream",
            r"C:\NUL.txt",
            r"C:\COM¹.zip",
            r"C:\folder\..\file.txt",
            r"\\host\share\file.txt",
            r"\\?\C:\file.txt",
            r"C:file.txt",
        ] {
            assert!(!local_path(Path::new(path)), "{path}");
        }
        assert!(!can_open(Path::new("safe.txt.exe")));
        assert!(can_open(Path::new("report.PDF")));
    }
}
