use super::Record;
use std::{
    cell::RefCell,
    io::{self, Write},
    path::Path,
    sync::mpsc,
    thread,
};
struct Writer {
    tx: mpsc::Sender<Vec<Record>>,
    handle: thread::JoinHandle<io::Result<()>>,
}
thread_local! {static ACTIVE:RefCell<Option<Writer>>=const{RefCell::new(None)};}
pub fn submit(path: &Path, records: Vec<Record>) -> io::Result<()> {
    ACTIVE.with_borrow_mut(|slot| {
        if slot.is_none() {
            let (tx, rx) = mpsc::channel::<Vec<Record>>();
            let path = path.to_owned();
            let handle = thread::Builder::new()
                .name("download-history".into())
                .spawn(move || {
                    let mut result = Ok(());
                    while let Ok(batch) = rx.recv() {
                        let latest = rx.try_iter().last().unwrap_or(batch);
                        result = (|| {
                            let mut file = tempfile::NamedTempFile::new_in(
                                path.parent().unwrap_or(Path::new(".")),
                            )?;
                            file.write_all(&serde_json::to_vec(&latest)?)?;
                            file.as_file().sync_all()?;
                            file.persist(&path).map_err(|e| e.error)?;
                            Ok(())
                        })();
                    }
                    result
                })?;
            *slot = Some(Writer { tx, handle });
        }
        slot.as_ref()
            .unwrap()
            .tx
            .send(records)
            .map_err(|_| io::Error::other("History writer stopped"))
    })
}
pub fn flush() -> io::Result<()> {
    if let Some(w) = ACTIVE.take() {
        drop(w.tx);
        w.handle
            .join()
            .map_err(|_| io::Error::other("History writer failed"))??;
    }
    Ok(())
}
#[test]
fn latest_snapshot_wins() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    std::fs::write(&path, "old").unwrap();
    submit(&path, vec![]).unwrap();
    flush().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"[]");
}
