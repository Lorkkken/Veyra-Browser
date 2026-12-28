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
    if folder && let Some(parent) = path.parent().filter(|parent| parent.is_dir()) {
        unsafe {
            let item = ILCreateFromPathW(&HSTRING::from(path.as_os_str()));
            if !item.is_null() {
                // With no child array, the absolute PIDL identifies the item to select.
                let result = SHOpenFolderAndSelectItems(item, None, 0);
                ILFree(Some(item));
                if result.is_ok() {
                    return result;
                }
            }
        }
        return shell_open(hwnd, parent);
    }
    if !folder && can_open(path) && std::fs::symlink_metadata(path).is_ok_and(|info| info.is_file())
    {
        shell_open(hwnd, path)
    } else {
        Err(Error::new(
            E_ACCESSDENIED,
            "The downloaded item is unavailable. Use Explorer for other file types.",
        ))
    }
}

pub(crate) fn directory() -> Result<PathBuf> {
    let path = if let Some(path) = crate::settings::read(|p| p.folder.clone()) {
        path
    } else {
        PathBuf::from(webview2_com::take_pwstr(unsafe {
            SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None)?
        }))
    };
    if !local_path(&path) || !path.is_dir() {
        return Err(Error::new(
            E_ACCESSDENIED,
            "Папка загрузок недоступна. Выберите другую папку в настройках.",
        ));
    }
    Ok(path)
}

pub fn open_downloads(hwnd: HWND) -> Result<()> {
    shell_open(hwnd, &directory()?)
}

pub(crate) fn available(path: &Path, busy: impl Fn(&Path) -> bool) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_component(n))
        .ok_or_else(|| Error::new(E_ACCESSDENIED, "Недопустимое имя файла."))?;
    let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or(name);
    let ext = &name[stem.len()..];
    for index in 0..10000 {
        let next = if index == 0 {
            path.to_owned()
        } else {
            path.with_file_name(format!("{stem} ({index}){ext}"))
        };
        if busy(&next) {
            continue;
        }
        match std::fs::symlink_metadata(&next) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(next),
            Ok(_) => continue,
            Err(e) => {
                return Err(Error::new(
                    E_ACCESSDENIED,
                    format!("Нет доступа к папке загрузок: {e}"),
                ));
            }
        }
    }
    Err(Error::new(
        E_FAIL,
        "Не удалось подобрать свободное имя файла.",
    ))
}

// Keep WebView2's safety checks and the original extension. A same-volume move
// without replacement also protects files created while a transfer was running.
pub struct Staging {
    folder: tempfile::TempDir,
    pub file: PathBuf,
}
impl Staging {
    pub fn automatic(
        suggested: &Path,
        size: Option<u64>,
        busy: impl Fn(&Path) -> bool,
    ) -> Result<(Self, PathBuf)> {
        let dir = directory()?;
        if let Some(size) = size {
            let mut free = 0;
            unsafe {
                windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                    &HSTRING::from(dir.as_os_str()),
                    Some(&mut free),
                    None,
                    None,
                )?;
            }
            if size > free {
                return Err(Error::new(E_FAIL, "Недостаточно места в папке загрузок."));
            }
        }
        let name = suggested.file_name().ok_or(E_ACCESSDENIED)?;
        let target = available(&dir.join(name), busy)?;
        let folder = tempfile::Builder::new()
            .prefix(".veyra-")
            .tempdir_in(dir)
            .map_err(|e| {
                Error::new(
                    E_ACCESSDENIED,
                    format!("Не удалось записать файл в папку загрузок: {e}"),
                )
            })?;
        let file = folder.path().join(name);
        Ok((Self { folder, file }, target))
    }

    pub fn finish(self, target: &mut PathBuf) -> Result<()> {
        let moved = (if target.try_exists().unwrap_or(true) {
            available(
                &target.with_file_name(self.file.file_name().unwrap()),
                |_| false,
            )
        } else {
            Ok(target.clone())
        })
        .and_then(|dest| {
            unsafe {
                windows::Win32::Storage::FileSystem::MoveFileW(
                    &HSTRING::from(self.file.as_os_str()),
                    &HSTRING::from(dest.as_os_str()),
                )?;
            }
            *target = dest;
            Ok(())
        });
        if let Err(e) = moved {
            let _ = self.folder.keep();
            *target = self.file;
            return Err(Error::new(
                E_FAIL,
                format!(
                    "Файл сохранён во временной папке {}. Не удалось переместить его: {e}",
                    target.display()
                ),
            ));
        }
        Ok(())
    }
}

fn shell_open(hwnd: HWND, target: &Path) -> Result<()> {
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
    fn collision_while_downloading_preserves_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let initial = dir.path().join("file.exe");
        std::fs::write(&initial, "original").unwrap();
        let mut target = available(&initial, |p| p.ends_with("file (1).exe")).unwrap();
        std::fs::write(dir.path().join("file (1).exe"), "other").unwrap();
        assert!(target.ends_with("file (2).exe"));
        let folder = tempfile::tempdir_in(dir.path()).unwrap();
        let file = folder.path().join("file.exe");
        std::fs::write(&target, "late").unwrap();
        std::fs::write(&file, "new").unwrap();
        Staging { folder, file }.finish(&mut target).unwrap();
        assert!(target.ends_with("file (3).exe"));
        assert_eq!(std::fs::read_to_string(initial).unwrap(), "original");
        assert_eq!(std::fs::read_to_string(target).unwrap(), "new");
    }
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
