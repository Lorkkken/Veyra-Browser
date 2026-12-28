mod edge;
mod panel;

use super::{address, chrome::UI, pages, report};
use crate::{
    downloads::{self, Manager, Status, paths},
    engine::{Environment, download::Request},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Instant,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{Error, Result},
};

pub const PICK: u32 = WM_APP + 4;
pub const REFRESH: u32 = WM_APP + 5;
pub const COMMAND: u32 = WM_APP + 6;
pub const TIMER: usize = 71;

thread_local! {
    static LOADED:Cell<bool>=const{Cell::new(false)};
static MODEL: RefCell<Manager> = RefCell::new(Manager::default());
    static PICKS: RefCell<VecDeque<(usize, Request)>> = const { RefCell::new(VecDeque::new()) };
    static COMMANDS: RefCell<VecDeque<Action>> = const { RefCell::new(VecDeque::new()) };
    static PICKING: Cell<bool> = const { Cell::new(false) };
    static NOTICE: Cell<bool> = const { Cell::new(false) };
    static TIMER_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static HISTORY_ERROR: Cell<bool> = const { Cell::new(false) };
}

fn post(hwnd: HWND, message: u32) -> bool {
    unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)) }.is_ok()
}

// Keep download history I/O off the first navigation path. Never overwrite a
// malformed history file with the in-memory fallback.
fn ensure_history(hwnd: HWND) {
    if !LOADED.get()
        && let Some(env) = pages::environment()
    {
        LOADED.set(true);
        if let Err(error) = load(&env) {
            report(hwnd, error)
        }
    }
}

fn load(env: &Environment) -> Result<()> {
    let path = env.profile()?.join("VeyraDownloads.json");
    match Manager::load(path) {
        Ok(model) => {
            MODEL.set(model);
            Ok(())
        }
        Err(error) => Err(Error::new(
            E_FAIL,
            format!("Could not read the download history. {error}"),
        )),
    }
}

pub fn clear_since(hwnd: HWND, since: u64) -> Result<()> {
    ensure_history(hwnd);
    MODEL
        .with_borrow_mut(|m| m.clear_since(since))
        .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    refresh(hwnd);
    Ok(())
}
fn save(hwnd: HWND) {
    if let Err(error) = MODEL.with_borrow(Manager::save)
        && !HISTORY_ERROR.replace(true)
    {
        report(
            hwnd,
            Error::new(
                E_FAIL,
                format!("Could not save the download history. {error}"),
            ),
        );
    }
}

pub fn enqueue(hwnd: HWND, tab: usize, request: Request) {
    if post(hwnd, PICK) {
        PICKS.with_borrow_mut(|queue| queue.push_back((tab, request)));
    }
}

pub fn pick(hwnd: HWND) -> Result<()> {
    if PICKING.replace(true) {
        return Ok(());
    }
    let result = pick_one(hwnd);
    PICKING.set(false);
    if PICKS.with_borrow(|queue| !queue.is_empty()) {
        post(hwnd, PICK);
    }
    result
}

fn pick_one(hwnd: HWND) -> Result<()> {
    let Some((tab, request)) = PICKS.with_borrow_mut(VecDeque::pop_front) else {
        return Ok(());
    };
    let Some(view) = pages::find_engine(tab) else {
        return Ok(());
    };
    ensure_history(hwnd);
    let suggested = request.suggested_path()?;
    let busy = |path: &std::path::Path| {
        let destination = path.to_string_lossy().to_lowercase();
        MODEL.with_borrow(|model| {
            model.entries.iter().any(|entry| {
                entry.live.is_some()
                    && entry.record.path.to_string_lossy().to_lowercase() == destination
            })
        })
    };
    let (staging, path) = if crate::settings::read(|p| p.ask_download) {
        panel::close();
        let Some(path) = paths::choose(hwnd, &suggested)? else {
            return Ok(());
        };
        if busy(&path) {
            return Err(Error::new(
                E_FAIL,
                "Другая загрузка уже использует это имя.",
            ));
        }
        (None, path)
    } else {
        let (stage, path) = paths::Staging::automatic(&suggested, request.size(), busy)?;
        (Some(stage), path)
    };
    let id = MODEL.with_borrow_mut(|model| {
        model.next = model
            .next
            .checked_add(1)
            .ok_or_else(|| Error::new(E_FAIL, "Download ID limit reached."))?;
        Ok::<_, Error>(model.next)
    })?;
    let operation = request.accept(staging.as_ref().map_or(&path, |s| &s.file))?;
    let subscription = match operation.subscribe(move || notice(hwnd)) {
        Ok(subscription) => subscription,
        Err(error) => {
            let _ = operation.cancel();
            return Err(error);
        }
    };
    MODEL.with_borrow_mut(|model| {
        model.add(
            id,
            path,
            downloads::Live {
                staging,
                operation,
                _subscription: subscription,
                _view: view,
                resumable: false,
                may_retry: false,
                paused: false,
                cancelling: false,
            },
        );
    });
    save(hwnd);
    super::chrome::update(hwnd, |s| s.download_started = Some(Instant::now()));
    update_indicator(hwnd);
    notice(hwnd);
    Ok(())
}

pub fn notice(hwnd: HWND) {
    if !NOTICE.replace(true) && !post(hwnd, REFRESH) {
        NOTICE.set(false);
    }
}

pub fn schedule(hwnd: HWND) {
    NOTICE.set(false);
    if !TIMER_ACTIVE.replace(true) && unsafe { SetTimer(Some(hwnd), TIMER, 220, None) } == 0 {
        refresh(hwnd);
    }
}

pub fn refresh(hwnd: HWND) {
    TIMER_ACTIVE.set(false);
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER);
    }
    let operations = MODEL.with_borrow(|model| {
        model
            .entries
            .iter()
            .filter_map(|entry| Some((entry.record.id, entry.live.as_ref()?.operation.clone())))
            .collect::<Vec<_>>()
    });
    let snapshots = operations
        .into_iter()
        .filter_map(|(id, operation)| Some((id, operation.snapshot().ok()?)))
        .collect::<Vec<_>>();
    let mut errors = Vec::new();
    let (changed, released) = MODEL.with_borrow_mut(|model| {
        let now = Instant::now();
        let mut changed = false;
        let mut released = Vec::new();
        for (id, snapshot) in snapshots {
            if let Some(entry) = model.entries.iter_mut().find(|entry| entry.record.id == id) {
                let before = entry.record.status;
                entry.update(snapshot, now);
                changed |= before != entry.record.status;
                if entry.record.status == Status::Complete
                    && let Some(stage) = entry.live.as_mut().and_then(|live| live.staging.take())
                    && let Err(e) = stage.finish(&mut entry.record.path)
                {
                    errors.push(e);
                }
                if entry.can_release() {
                    released.extend(entry.live.take());
                }
            }
        }
        (changed, released)
    });
    drop(released);
    for e in errors {
        report(hwnd, e);
    }
    if changed {
        save(hwnd);
    }
    update_indicator(hwnd);
    publish();
}

fn update_indicator(hwnd: HWND) {
    let progress = MODEL.with_borrow(Manager::progress);
    if UI.with_borrow(|state| state.download_progress) != progress {
        super::chrome::update(hwnd, |state| state.download_progress = progress);
    }
}

pub(super) fn publish() {
    let scheme = UI.with_borrow(|state| state.scheme);
    let mut views = pages::download_views();
    views.extend(panel::view());
    for view in views {
        let _ = view
            .publish_downloads(|compact| MODEL.with_borrow(|model| model.payload(scheme, compact)));
    }
}

enum Action {
    OpenPage,
    ClosePanel,
    Pause(u64),
    Resume(u64),
    Retry(u64),
    Cancel(u64),
    Open(u64, bool),
    Folder,
    Remove(Option<u64>),
    Relayout,
}

pub fn command(hwnd: HWND, value: &str, panel: bool) {
    if value == "ready" {
        ensure_history(hwnd);
        publish();
        return;
    }
    let action = match value {
        "all" if panel => Action::OpenPage,
        "close" if panel => Action::ClosePanel,
        "downloads-folder" => Action::Folder,
        "clear" => Action::Remove(None),
        "reflow" if panel => Action::Relayout,
        value => {
            let Some((verb, id)) = value.split_once(':') else {
                return;
            };
            let Ok(id) = id.parse() else { return };
            match verb {
                "pause" => Action::Pause(id),
                "resume" => Action::Resume(id),
                "retry" => Action::Retry(id),
                "cancel" => Action::Cancel(id),
                "open" => Action::Open(id, false),
                "folder" => Action::Open(id, true),
                "remove" => Action::Remove(Some(id)),
                _ => return,
            }
        }
    };
    if post(hwnd, COMMAND) {
        COMMANDS.with_borrow_mut(|queue| queue.push_back(action));
    }
}

pub fn run_command(hwnd: HWND) -> Result<()> {
    let Some(action) = COMMANDS.with_borrow_mut(VecDeque::pop_front) else {
        return Ok(());
    };
    match action {
        Action::OpenPage => open_page(hwnd),
        Action::ClosePanel => {
            panel::dismiss();
            Ok(())
        }
        Action::Open(id, folder) => {
            let path = MODEL.with_borrow(|m| {
                m.entries
                    .iter()
                    .find(|entry| entry.record.id == id && entry.record.status == Status::Complete)
                    .map(|entry| entry.record.path.clone())
            });
            if let Some(path) = path {
                paths::open(hwnd, &path, folder)?;
            }
            Ok(())
        }
        Action::Pause(id) => control(hwnd, id, Control::Pause),
        Action::Resume(id) => control(hwnd, id, Control::Resume),
        Action::Retry(id) => control(hwnd, id, Control::Retry),
        Action::Cancel(id) => control(hwnd, id, Control::Cancel),
        Action::Folder => paths::open_downloads(hwnd),
        Action::Relayout => {
            panel::reposition(hwnd);
            Ok(())
        }
        Action::Remove(id) => {
            if MODEL.with_borrow_mut(|model| model.remove(id)) {
                save(hwnd);
                publish();
            }
            Ok(())
        }
    }
}

#[derive(Clone, Copy)]
enum Control {
    Pause,
    Resume,
    Retry,
    Cancel,
}

fn control(hwnd: HWND, id: u64, control: Control) -> Result<()> {
    let operation = MODEL.with_borrow(|model| {
        let entry = model.entries.iter().find(|entry| entry.record.id == id)?;
        Some((entry.live.as_ref()?.operation.clone(), entry.record.status))
    });
    let Some((operation, status)) = operation else {
        return Ok(());
    };
    match control {
        Control::Pause if status == Status::Downloading => operation.pause()?,
        Control::Resume if status == Status::Paused && operation.snapshot()?.resumable => {
            operation.resume()?
        }
        Control::Retry if status == Status::Interrupted && operation.snapshot()?.resumable => {
            operation.resume()?
        }
        Control::Cancel => operation.cancel()?,
        _ => return Ok(()),
    }
    MODEL.with_borrow_mut(|model| {
        if let Some(live) = model
            .entries
            .iter_mut()
            .find(|entry| entry.record.id == id)
            .and_then(|entry| entry.live.as_mut())
        {
            live.paused = matches!(control, Control::Pause);
            live.cancelling = matches!(control, Control::Cancel);
        }
    });
    notice(hwnd);
    Ok(())
}

pub fn open_page(hwnd: HWND) -> Result<()> {
    panel::close();
    let index = UI.with_borrow(|state| {
        state
            .tabs
            .pages
            .iter()
            .position(|page| page.url == downloads::URL)
    });
    if let Some(index) = index {
        pages::select(hwnd, index)
    } else {
        pages::open(hwnd, usize::MAX, downloads::URL.into())
    }
}

pub fn toggle(hwnd: HWND) -> Result<()> {
    address::hide();
    ensure_history(hwnd);
    panel::toggle(hwnd)
}

pub fn dismiss() {
    panel::dismiss();
}

pub fn is_panel(hwnd: HWND) -> bool {
    panel::owns(hwnd)
}

pub fn refresh_theme() {
    panel::refresh_edge();
}

pub fn reposition(hwnd: HWND) {
    panel::reposition(hwnd);
}

pub fn shutdown(hwnd: HWND) {
    panel::close();
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER);
    }
    drop(PICKS.take());
    // Commit completed transfers even if the last progress timer has not fired.
    refresh(hwnd);
    let mut model = MODEL.take();
    for entry in &mut model.entries {
        if let Some(live) = entry.live.take()
            && !entry.can_release()
        {
            let _ = live.operation.cancel();
            entry.record.status = Status::Interrupted;
        }
    }
    let _ = model.save();
}
