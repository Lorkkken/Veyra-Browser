use super::{Preferences, failure};
use std::sync::Arc;
use std::{
    cell::{Cell, RefCell},
    fs,
    io::{self, Write},
    path::Path,
    sync::mpsc::{self, Sender},
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::Result,
};

pub const WRITE_ERROR: u32 = WM_APP + 21;
struct Writer {
    tx: Sender<Arc<Preferences>>,
    thread: JoinHandle<io::Result<()>>,
}
thread_local! {
    static OWNER:Cell<usize>=const{Cell::new(0)};
    static WRITER:RefCell<Option<Writer>>=const{RefCell::new(None)};
}
pub fn writer_window(hwnd: HWND) {
    OWNER.set(hwnd.0 as usize)
}

fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

// One lazy writer owns the file. Bursts collapse to the most recent full snapshot.
pub(super) fn submit(path: &Path, prefs: Arc<Preferences>, previous: Arc<String>) -> Result<()> {
    WRITER.with_borrow_mut(|slot| {
        if slot.is_none() {
            let (tx, rx) = mpsc::channel::<Arc<Preferences>>();
            let path = path.to_owned();
            let owner = OWNER.get();
            let thread = thread::Builder::new()
                .name("preferences".into())
                .spawn(move || {
                    let mut last = Ok(());
                    let mut image = previous;
                    let background = path.with_file_name("VeyraBackground.txt");
                    while let Ok(next) = rx.recv() {
                        let latest = rx.try_iter().last().unwrap_or(next);
                        last = (|| -> io::Result<()> {
                            if !latest.image.is_empty() && !Arc::ptr_eq(&latest.image, &image) {
                                save(&background, latest.image.as_bytes())?;
                                image = latest.image.clone();
                            }
                            save(&path, &serde_json::to_vec(&*latest)?)?;
                            if latest.image.is_empty() && !image.is_empty() {
                                fs::remove_file(&background)?;
                                image = latest.image.clone();
                            }
                            Ok(())
                        })();
                        if last.is_err() && owner != 0 {
                            // Only post a status signal. No COM objects cross threads.
                            unsafe {
                                let _ = PostMessageW(
                                    Some(HWND(owner as _)),
                                    WRITE_ERROR,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                        }
                    }
                    last
                })
                .map_err(failure)?;
            *slot = Some(Writer { tx, thread });
        }
        slot.as_ref().unwrap().tx.send(prefs).map_err(failure)
    })
}

// Drain only when the message pump has stopped or the profile is being replaced.
pub fn flush() -> Result<()> {
    if let Some(writer) = WRITER.take() {
        drop(writer.tx);
        writer
            .thread
            .join()
            .map_err(|_| failure("writer stopped"))?
            .map_err(failure)?;
    }
    Ok(())
}
