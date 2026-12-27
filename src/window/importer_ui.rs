use super::{pages, preferences};
use crate::{
    downloads::paths,
    importer::{self, BrowserImportManager, Cancel, Options, Profile},
    settings,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    sync::{atomic::Ordering, mpsc},
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::{Error, Result},
};
pub const DONE: u32 = WM_APP + 37;
#[derive(serde::Deserialize)]
pub enum Command {
    Scan,
    Folder { browser: String },
    Inspect { index: usize },
    Apply { index: usize, options: Options },
    Cancel,
}
enum Event {
    Progress(String),
    Profiles(Vec<Profile>, Vec<String>),
    Inspected(usize, std::result::Result<Value, String>),
    Imported(std::result::Result<BrowserImportManager, String>),
}
#[derive(Default)]
struct State {
    owner: usize,
    profiles: Vec<Profile>,
    cancel: Cancel,
    rx: Option<mpsc::Receiver<Event>>,
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}
fn send(id: usize, data: Value) -> Result<()> {
    if let Some(view) = pages::find_engine(id)
        && view.preferences_url()? == settings::GENERAL
    {
        view.publish_preferences(&json!({"importState":data}))?
    }
    Ok(())
}
fn worker(
    hwnd: HWND,
    id: usize,
    job: impl FnOnce(Cancel, &dyn Fn(Event)) -> Event + Send + 'static,
) -> Result<()> {
    let owner = hwnd.0 as usize;
    let (tx, rx) = mpsc::channel();
    let cancel = Cancel::default();
    let stop = cancel.clone();
    std::thread::Builder::new()
        .name("browser-import".into())
        .spawn(move || {
            let post = |e| {
                if tx.send(e).is_ok() {
                    unsafe {
                        let _ = PostMessageW(Some(HWND(owner as _)), DONE, WPARAM(0), LPARAM(0));
                    }
                }
            };
            post(job(stop, &post))
        })
        .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    STATE.with_borrow_mut(|s| {
        s.owner = id;
        s.cancel = cancel;
        s.rx = Some(rx);
    });
    send(id, json!({"busy":true,"text":"Чтение профиля…"}))
}
pub fn run(hwnd: HWND, id: usize, cmd: Command) -> Result<()> {
    if matches!(cmd, Command::Cancel) {
        STATE.with_borrow_mut(|s| {
            if s.owner == id {
                s.cancel.store(true, Ordering::Relaxed)
            }
        });
        return Ok(());
    }
    if STATE.with_borrow(|s| s.rx.is_some()) {
        return send(
            id,
            json!({"text":"Дождитесь завершения операции и обновите список"}),
        );
    }
    if matches!(cmd, Command::Scan) {
        return worker(hwnd, id, move |_, _| {
            let (list, messages) = importer::scan();
            Event::Profiles(list, messages)
        });
    }
    if STATE.with_borrow(|s| s.owner != id) {
        return send(
            id,
            json!({"text":"Обновите список профилей в этой вкладке"}),
        );
    }
    let index = match cmd {
        Command::Folder { browser } => {
            if let Some(path) = paths::folder(hwnd)? {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let payload = STATE.with_borrow_mut(|s| {
                    let index = s
                        .profiles
                        .iter()
                        .position(|p| p.path == path && p.browser == browser)
                        .unwrap_or_else(|| {
                            s.profiles.push(Profile {
                                browser,
                                name,
                                path,
                            });
                            s.profiles.len() - 1
                        });
                    json!({"profiles":s.profiles,"chosen":index})
                });
                return send(id, payload);
            }
            return Ok(());
        }
        Command::Apply { index, .. } | Command::Inspect { index } => index,
        _ => return Ok(()),
    };
    let Some(profile) = STATE.with_borrow(|s| s.profiles.get(index).cloned()) else {
        return send(id, json!({"text":"Профиль не найден. Обновите список."}));
    };
    worker(hwnd, id, move |cancel, post| {
        if let Command::Apply { options, .. } = cmd {
            Event::Imported(BrowserImportManager::read(
                &profile.path,
                profile.browser == "Firefox",
                options,
                &cancel,
                |text| post(Event::Progress(text.into())),
            ))
        } else {
            Event::Inspected(index, profile.preview(&cancel))
        }
    })
}
fn commit(hwnd: HWND, id: usize, data: BrowserImportManager) -> Result<()> {
    let mut count = 0;
    let result = (|| -> Result<()> {
        settings::transaction(|p| {
            count = data.merge(p);
            Ok(())
        })?;
        preferences::changed(hwnd)?;
        super::layout(hwnd);
        for url in &data.tabs {
            pages::open(hwnd, usize::MAX, url.clone())?
        }
        Ok(())
    })();
    let text = match result {
        Ok(()) => format!(
            "Импорт завершён. Новых закладок и посещений — {count}. {}",
            data.summary()
        ),
        Err(e) => format!(
            "Ошибка сохранения или обновления интерфейса — {}",
            e.code().0
        ),
    };
    send(id, json!({"text":text}))
}
pub fn finish(hwnd: HWND) -> Result<()> {
    let Some((id, event)) = STATE.with_borrow_mut(|s| {
        let event = s.rx.as_ref()?.try_recv().ok()?;
        if !matches!(event, Event::Progress(_)) {
            s.rx = None
        }
        Some((s.owner, event))
    }) else {
        return Ok(());
    };
    if STATE.with_borrow(|s| s.cancel.load(Ordering::Relaxed)) {
        if matches!(event, Event::Progress(_)) {
            return Ok(());
        }
        return send(id, json!({"text":"Отменено"}));
    }
    if !pages::find_engine(id)
        .is_some_and(|v| v.preferences_url().is_ok_and(|u| u == settings::GENERAL))
    {
        return Ok(());
    }
    match event {
        Event::Profiles(list, messages) => {
            let payload = json!({"profiles":list,"messages":messages});
            STATE.with_borrow_mut(|s| s.profiles = list);
            send(id, payload)
        }
        Event::Progress(text) => send(id, json!({"text":text,"busy":true})),
        Event::Inspected(index, Ok(info)) => send(id, json!({"info":info,"index":index})),
        Event::Imported(Ok(data)) => commit(hwnd, id, data),
        Event::Inspected(_, Err(e)) | Event::Imported(Err(e)) => {
            send(id, json!({"text":format!("Ошибка чтения — {e}")}))
        }
    }
}
