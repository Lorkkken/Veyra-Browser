pub mod paths;
use crate::engine::{
    Engine,
    download::{Operation, Snapshot, State, Subscription},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const URL: &str = "https://downloads.veyra.invalid/";
pub const PANEL: &str = "https://downloads.veyra.invalid/panel";
pub const FILTER: &str = "https://downloads.veyra.invalid/*";
pub fn is_page(url: &str) -> bool {
    matches!(url, URL | PANEL)
}

pub fn html(scheme: crate::theme::Scheme, panel: bool) -> String {
    crate::new_tab::themed_html(include_str!("page.html"), scheme)
        .replace("@view@", if panel { "panel" } else { "page" })
}

const HISTORY_LIMIT: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Downloading,
    Paused,
    Complete,
    Interrupted,
    Cancelled,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: u64,
    pub path: PathBuf,
    pub status: Status,
    pub received: u64,
    pub total: Option<u64>,
    pub started: u64,
}

pub struct Entry {
    pub record: Record,
    pub live: Option<Live>,
    sample: (Instant, u64),
    speed: u64,
    failure: Option<&'static str>,
}

pub struct Live {
    pub staging: Option<paths::Staging>,
    pub operation: Operation,
    // Removing the callbacks precedes releasing the originating controller.
    pub _subscription: Subscription,
    pub _view: Rc<Engine>,
    pub resumable: bool,
    pub may_retry: bool,
    pub paused: bool,
    pub cancelling: bool,
}

impl Entry {
    fn new(record: Record, live: Option<Live>) -> Self {
        Self {
            record,
            live,
            sample: (Instant::now(), 0),
            speed: 0,
            failure: None,
        }
    }

    pub fn update(&mut self, snapshot: Snapshot, now: Instant) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        let status = match snapshot.state {
            State::Complete => Status::Complete,
            State::Transferring => Status::Downloading,
            _ if live.cancelling => Status::Cancelled,
            _ if live.paused && snapshot.resumable => Status::Paused,
            State::Stopped if !snapshot.resumable => Status::Cancelled,
            _ => Status::Interrupted,
        };
        let elapsed = now.saturating_duration_since(self.sample.0);
        if status != Status::Downloading
            || self.record.status != status
            || snapshot.received < self.sample.1
        {
            self.sample = (now, snapshot.received);
            self.speed = 0;
        } else if elapsed >= Duration::from_millis(500) {
            self.speed = (snapshot.received.saturating_sub(self.sample.1) as f64
                / elapsed.as_secs_f64()) as u64;
            self.sample = (now, snapshot.received);
        }
        live.resumable = snapshot.resumable;
        live.may_retry = snapshot.may_retry;
        self.failure = snapshot.failure;
        self.record.status = status;
        self.record.received = snapshot.received;
        self.record.total = snapshot.total;
    }

    pub fn can_release(&self) -> bool {
        matches!(self.record.status, Status::Complete | Status::Cancelled)
            || (self.record.status == Status::Interrupted
                && self
                    .live
                    .as_ref()
                    .is_some_and(|live| !live.resumable && !live.may_retry))
    }

    fn eta(&self) -> Option<u64> {
        self.record
            .total?
            .saturating_sub(self.record.received)
            .checked_div(self.speed)
    }
}

#[derive(Default)]
pub struct Manager {
    pub entries: VecDeque<Entry>,
    pub next: u64,
    pub history: Option<PathBuf>,
}

impl Manager {
    pub fn progress(&self) -> Option<f32> {
        let (active, received, total) = self
            .entries
            .iter()
            .filter(|entry| entry.record.status == Status::Downloading)
            .fold((false, 0_f64, 0_f64), |(_, received, total), entry| {
                let size = entry.record.total.unwrap_or(0);
                (
                    true,
                    received + entry.record.received.min(size) as f64,
                    total + size as f64,
                )
            });
        active.then_some({
            if total > 0. {
                (received / total) as f32
            } else {
                0.
            }
        })
    }

    pub fn remove(&mut self, id: Option<u64>) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.live.is_some() || id.is_some_and(|id| id != entry.record.id));
        self.entries.len() != before
    }

    pub fn load(path: PathBuf) -> std::io::Result<Self> {
        let records = match fs::File::open(&path) {
            Ok(file) => serde_json::from_reader::<_, Vec<Record>>(std::io::Read::take(
                file,
                8 * 1024 * 1024,
            ))?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(err),
        };
        let mut manager = Self {
            history: Some(path),
            ..Self::default()
        };
        for mut record in records.into_iter().take(HISTORY_LIMIT) {
            if !paths::local_path(&record.path) {
                continue;
            }
            if matches!(record.status, Status::Downloading | Status::Paused) {
                record.status = Status::Interrupted;
            }
            manager.next = manager.next.max(record.id);
            manager.entries.push_back(Entry::new(record, None));
        }
        Ok(manager)
    }

    pub fn add(&mut self, id: u64, path: PathBuf, live: Live) {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.entries.push_front(Entry::new(
            Record {
                id,
                path,
                status: Status::Downloading,
                received: 0,
                total: None,
                started,
            },
            Some(live),
        ));
        while self.entries.len() > HISTORY_LIMIT {
            let Some(index) = self.entries.iter().rposition(|entry| entry.live.is_none()) else {
                break;
            };
            self.entries.remove(index);
        }
    }

    pub fn clear_since(&mut self, since: u64) -> std::io::Result<()> {
        if self.history.is_none() {
            return Err(std::io::Error::other("История загрузок недоступна"));
        }
        self.entries
            .retain(|e| e.live.is_some() || e.record.started < since);
        self.save()?;
        writer::flush()
    }
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.history else {
            return Ok(());
        };
        let records: Vec<_> = self
            .entries
            .iter()
            .take(HISTORY_LIMIT)
            .map(|entry| entry.record.clone())
            .collect();
        writer::submit(path, records)
    }

    pub fn payload(&self, scheme: crate::theme::Scheme, panel: bool) -> serde_json::Value {
        let items: Vec<_> = self
            .entries
            .iter()
            .take(if panel { 20 } else { usize::MAX })
            .map(|entry| {
                let record = &entry.record;
                let name = record
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                serde_json::json!({
                    "id":record.id.to_string(),"name":name,"status":record.status,"failure":entry.failure,
                    "received":record.received,"total":record.total,"started":record.started,
                    "speed":entry.speed,"eta":entry.eta(),
                    "pause":record.status==Status::Downloading && entry.live.is_some(),
                    "resume":record.status==Status::Paused && entry.live.as_ref().is_some_and(|live|live.resumable),
                    "retry":record.status==Status::Interrupted && entry.live.as_ref().is_some_and(|live|live.resumable),
                    "cancel":entry.live.is_some() && !entry.can_release(),
                    "open":record.status==Status::Complete && paths::can_open(&record.path),
                    "folder":record.status==Status::Complete,
                    "remove":entry.live.is_none()
                })
            })
            .collect();
        serde_json::json!({"theme":scheme.name(),"items":items,
            "clear":self.entries.iter().any(|entry| entry.live.is_none())})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_progress_weights_active_downloads_and_ignores_unknown_sizes() {
        let mut model = Manager::default();
        let record = |id, status, received, total| {
            Entry::new(
                Record {
                    id,
                    status,
                    received,
                    total,
                    path: PathBuf::new(),
                    started: 0,
                },
                None,
            )
        };
        assert_eq!(model.progress(), None);
        model
            .entries
            .push_back(record(1, Status::Downloading, 200, None));
        assert_eq!(model.progress(), Some(0.));
        model
            .entries
            .push_back(record(2, Status::Downloading, 10, Some(100)));
        model
            .entries
            .push_back(record(3, Status::Downloading, 190, Some(300)));
        model
            .entries
            .push_back(record(4, Status::Paused, 500, Some(500)));
        assert_eq!(model.progress(), Some(0.5));
    }
}

mod writer;
pub use writer::flush as flush_history;

#[test]
fn history_clear_keeps_files() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("keep.txt");
    fs::write(&target, "data").unwrap();
    let history = dir.path().join("records.json");
    let rows = [10, 20].map(|started| Record {
        id: started,
        path: target.clone(),
        started,
        status: Status::Complete,
        received: 4,
        total: Some(4),
    });
    fs::write(&history, serde_json::to_vec(&rows).unwrap()).unwrap();
    let mut model = Manager::load(history.clone()).unwrap();
    model.clear_since(20).unwrap();
    assert_eq!(Manager::load(history).unwrap().entries.len(), 1);
    assert_eq!(fs::read(target).unwrap(), b"data");
}
