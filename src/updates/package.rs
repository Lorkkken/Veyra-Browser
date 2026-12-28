use super::{Offer, SETUP, api, trust};
use reqwest::blocking::{Client, Response};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{Error, HSTRING, Result as WinResult, w},
};

pub struct Verified {
    lock: File,
    directory: tempfile::TempDir,
    pub signed: bool,
}
impl Verified {
    // A standalone EXE is never passed to the installer launcher.
    pub fn save(
        mut self,
        folder: &std::path::Path,
        name: &str,
    ) -> Result<std::path::PathBuf, String> {
        let target = crate::downloads::paths::available(&folder.join(name), |_| false)
            .map_err(|e| e.to_string())?;
        let mut write = || -> std::io::Result<()> {
            let mut temp = tempfile::NamedTempFile::new_in(folder)?;
            self.lock.rewind()?;
            std::io::copy(&mut self.lock, &mut temp)?;
            temp.as_file().sync_all()?;
            let mut zone = temp.path().as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
            temp.persist_noclobber(&target)?;
            Ok(())
        };
        write().map_err(|e| e.to_string())?;
        Ok(target)
    }
    // The normal Shell open path preserves Windows reputation and elevation prompts.
    pub fn launch(self) -> WinResult<()> {
        let dir = self.directory.path();
        let path = HSTRING::from(dir.join(SETUP).as_os_str());
        let cwd = HSTRING::from(dir.as_os_str());
        let result = unsafe { ShellExecuteW(None, w!("open"), &path, None, &cwd, SW_SHOWNORMAL) };
        if (result.0 as isize) <= 32 {
            return Err(Error::new(E_FAIL, "Не удалось запустить установщик"));
        }
        // Inno Setup must be able to reopen the package after the browser exits.
        let _ = self.directory.keep();
        Ok(())
    }
}
fn get(http: &Client, a: &super::Asset) -> Result<Response, String> {
    let response = http
        .get(&a.browser_download_url)
        .timeout(Duration::from_secs(300))
        .send()
        .map_err(|e| e.without_url().to_string())?;
    if response.status() != 200 || response.content_length().is_some_and(|n| n != a.size) {
        return Err(format!(
            "Ошибка загрузки {} (HTTP {})",
            a.name,
            response.status()
        ));
    }
    Ok(response)
}
pub(super) fn expected(digest: Option<&str>, sums: Option<&str>) -> Result<String, String> {
    expected_for(SETUP, digest, sums)
}
fn expected_for(
    filename: &str,
    digest: Option<&str>,
    sums: Option<&str>,
) -> Result<String, String> {
    let mut hash = None;
    let mut add = |value: &str| -> Result<(), String> {
        if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Некорректная SHA-256".into());
        }
        let value = value.to_ascii_lowercase();
        if hash.as_ref().is_some_and(|h| h != &value) {
            return Err("Контрольные суммы GitHub и файла не совпадают".into());
        }
        hash = Some(value);
        Ok(())
    };
    if let Some(value) = digest {
        add(value.strip_prefix("sha256:").ok_or("Неизвестный digest")?)?;
    }
    if let Some(body) = sums {
        let mut found = false;
        for line in body.trim_start_matches('\u{feff}').lines() {
            let mut fields = line.split_whitespace();
            if let (Some(value), Some(name), None) = (fields.next(), fields.next(), fields.next())
                && name.trim_start_matches('*') == filename
            {
                add(value)?;
                found = true;
            }
        }
        if !found {
            return Err("В SHA256SUMS.txt нет нужного EXE".into());
        }
    }
    hash.ok_or_else(|| "Нет SHA-256".into())
}
pub(super) fn verify(reader: impl Read, size: u64, hash: &str) -> Result<(), String> {
    let mut sha = Sha256::new();
    let count = std::io::copy(&mut reader.take(size + 1), &mut sha).map_err(|e| e.to_string())?;
    if count != size || format!("{:x}", sha.finalize()) != hash {
        return Err("Размер или SHA-256 файла не совпадает".into());
    }
    Ok(())
}
pub fn download(offer: &Offer) -> Result<Verified, String> {
    if !offer.version.cmp_precedence(&super::installed()?).is_gt() {
        return Err("Версия не новее установленной".into());
    }
    let http = api::client()?;
    let sums = if let Some(asset) = &offer.sums {
        let bytes = api::read(get(&http, asset)?, asset.size)?;
        if bytes.len() as u64 != asset.size {
            return Err("Неполный SHA256SUMS.txt".into());
        }
        Some(String::from_utf8(bytes).map_err(|_| "Неверный формат SHA256SUMS.txt")?)
    } else {
        None
    };
    let hash = expected_for(
        &offer.binary.name,
        offer.binary.digest.as_deref(),
        sums.as_deref(),
    )?;
    let directory = tempfile::Builder::new()
        .prefix("Veyra-update-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let path = directory.path().join(SETUP);
    let response = get(&http, &offer.binary)?;
    let size = offer.binary.size;
    let write = || -> std::io::Result<File> {
        let mut file = File::create_new(&path)?;
        std::io::copy(&mut response.take(size + 1), &mut file)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        fs::write(
            directory.path().join(format!("{SETUP}:Zone.Identifier")),
            b"[ZoneTransfer]\r\nZoneId=3\r\n",
        )?;
        OpenOptions::new().read(true).share_mode(1).open(&path)
    };
    let lock = write().map_err(|e| e.to_string())?;
    verify(&lock, size, &hash)?;
    if super::normalize(&trust::product_version(&path)?)
        .ok()
        .as_ref()
        != Some(&offer.version)
    {
        return Err("Версия файла не совпадает с тегом релиза".into());
    }
    let signed = trust::signature(&path)?;
    Ok(Verified {
        lock,
        directory,
        signed,
    })
}

#[test]
fn standalone_copy_preserves_existing_file_and_zone() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(SETUP);
    fs::write(&path, "content").unwrap();
    let lock = File::open(&path).unwrap();
    let target = tempfile::tempdir().unwrap();
    let original = target.path().join("Veyra-1.0.0.exe");
    fs::write(&original, "original").unwrap();
    let saved = Verified {
        lock,
        directory,
        signed: false,
    }
    .save(target.path(), "Veyra-1.0.0.exe")
    .unwrap();
    assert_eq!(fs::read_to_string(original).unwrap(), "original");
    assert_eq!(fs::read_to_string(&saved).unwrap(), "content");
    assert!(
        fs::read_to_string(format!("{}:Zone.Identifier", saved.display()))
            .unwrap()
            .contains("ZoneId=3")
    );
}
