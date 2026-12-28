use super::{pages, session};

fn badge(hwnd: HWND) {
    let visible = settings::read(|p| {
        STATE.with_borrow(|s| {
            s.current
                .as_ref()
                .is_some_and(|current| p.updates.badge(current))
        })
    });
    if super::chrome::UI.with_borrow(|s| s.update_badge) != visible {
        super::chrome::update(hwnd, |s| s.update_badge = visible);
        super::layout(hwnd);
    }
}
fn refresh() {
    let updates = settings::read(|p| model(&p.updates));
    for view in pages::views() {
        if view
            .preferences_url()
            .is_ok_and(|url| url == settings::GENERAL)
        {
            let _ = view.publish_preferences(&serde_json::json!({"updates":updates}));
        }
    }
}
use crate::{
    settings,
    updates::{self, Channel, Offer, Preferences, api, now, package},
};
use serde::Deserialize;
use std::{cell::RefCell, sync::mpsc};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{Error, HSTRING, Result, w},
};

pub const TIMER: usize = 97;
pub const DONE: u32 = WM_APP + 32;
#[derive(Deserialize)]
pub enum Command {
    Check,
    Automatic(bool),
    Notify(bool),
    Channel(Channel),
    Later,
    Skip,
    Install,
}
enum Reply {
    Checked(
        api::Cache,
        std::result::Result<updates::Catalog, api::Failure>,
    ),
    Downloaded(std::result::Result<package::Verified, String>),
    Saved(std::result::Result<std::path::PathBuf, String>),
}
#[derive(Default)]
struct State {
    current: Option<semver::Version>,
    status: String,
    diagnostics: Vec<String>,
    offer: Option<Offer>,
    pending: Option<mpsc::Receiver<Reply>>,
    cache: api::Cache,
    approved: Option<package::Verified>,
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}
pub fn start(hwnd: HWND) {
    STATE.with_borrow_mut(|s| match updates::installed() {
        Ok(v) => {
            s.current = Some(v);
            s.status = "Проверка ещё не выполнялась в этом окне".into();
        }
        Err(e) => s.status = e,
    });
    badge(hwnd);
    schedule(hwnd);
}
pub fn model(p: &Preferences) -> serde_json::Value {
    STATE.with_borrow(|s|{
        let o=s.offer.as_ref();
        serde_json::json!({"current":s.current.as_ref().map(ToString::to_string),"channel":p.channel,
            "notify":p.notify,"automatic":p.automatic,"busy":s.pending.is_some()||s.approved.is_some(),"status":s.status,
            "standalone":o.is_some_and(|o|!o.installer()),"latest":p.latest,"successful":p.successful,"diagnostics":s.diagnostics,"version":o.map(|v|v.version.to_string()),"notes":o.map(|v|&v.notes),"skipped":p.skipped})
    })
}
fn worker(hwnd: HWND, status: &str, job: impl FnOnce() -> Reply + Send + 'static) -> Result<()> {
    let (tx, rx) = mpsc::channel();
    let owner = hwnd.0 as usize;
    std::thread::Builder::new()
        .name("veyra-update".into())
        .spawn(move || {
            if tx.send(job()).is_ok() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(owner as _)), DONE, WPARAM(0), LPARAM(0));
                }
            }
        })
        .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    STATE.with_borrow_mut(|s| {
        s.status = status.into();
        s.pending = Some(rx)
    });
    Ok(())
}
pub fn automatic(hwnd: HWND) -> Result<()> {
    let prefs = settings::read(|p| p.updates.clone());
    let at = now();
    if prefs.due(at) {
        run(hwnd, Command::Check)?;
    }
    schedule(hwnd);
    Ok(())
}
fn schedule(hwnd: HWND) {
    let prefs = settings::read(|p| p.updates.clone());
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER);
        if prefs.automatic
            && STATE
                .with_borrow(|s| s.current.is_some() && s.pending.is_none() && s.approved.is_none())
        {
            let wait = prefs.next_check().saturating_sub(now()).clamp(1, 86400);
            SetTimer(Some(hwnd), TIMER, wait as u32 * 1000, None);
        }
    }
}
pub fn run(hwnd: HWND, command: Command) -> Result<()> {
    if STATE.with_borrow(|s| s.pending.is_some() || s.approved.is_some()) {
        return Ok(());
    }
    match command {
        Command::Check => {
            let p = settings::read(|p| p.updates.clone());
            if STATE.with_borrow(|s| s.current.is_none()) {
                return Ok(());
            }
            if p.retry > now() {
                STATE.with_borrow_mut(|s| {
                    s.status = format!(
                        "Превышен лимит запросов GitHub API. Повторите через {} мин.",
                        (p.retry.saturating_sub(now())).div_ceil(60)
                    )
                });
            } else {
                settings::change(|prefs| {
                    prefs.updates.last = now();
                    prefs.updates.later = 0;
                    Ok(())
                })?;
                let mut cache = STATE.with_borrow_mut(|s| {
                    s.offer = None;
                    s.diagnostics.clear();
                    std::mem::take(&mut s.cache)
                });
                worker(
                    hwnd,
                    "Проверка обновлений…",
                    move || {
                        let reply = api::check(&mut cache, p.channel);
                        Reply::Checked(cache, reply)
                    },
                )?;
            }
        }
        Command::Notify(enabled) => settings::change(|p| {
            p.updates.notify = enabled;
            Ok(())
        })?,
        Command::Automatic(enabled) => {
            settings::change(|p| {
                p.updates.automatic = enabled;
                Ok(())
            })?;
        }
        Command::Channel(channel) => {
            settings::change(|p| {
                p.updates.channel = channel;
                p.updates.latest = None;
                p.updates.notice = None;
                Ok(())
            })?;
            STATE.with_borrow_mut(|s| {
                s.offer = None;
                s.diagnostics.clear();
                if s.current.is_some() {
                    s.status = "Проверьте обновления для выбранного канала".into()
                }
            });
        }
        Command::Skip | Command::Later => {
            let Some(o) = STATE.with_borrow(|s| s.offer.clone()) else {
                return Ok(());
            };
            let skip = matches!(command, Command::Skip);
            settings::change(|p| {
                if skip {
                    p.updates.skipped = Some(o.version.to_string())
                } else {
                    p.updates.later = now() + 86400
                }
                Ok(())
            })?;
            STATE.with_borrow_mut(|s| {
                s.offer = None;
                s.status = if skip {
                    format!("Версия {} пропущена", o.version)
                } else {
                    "Отложено до следующей проверки".into()
                }
            });
        }
        Command::Install => {
            let Some(o) = STATE.with_borrow(|s| s.offer.clone()) else {
                return Ok(());
            };
            if o.installer() {
                worker(
                    hwnd,
                    "Загрузка и проверка установщика…",
                    move || Reply::Downloaded(package::download(&o)),
                )?;
            } else {
                let folder = crate::downloads::paths::directory()?;
                worker(
                    hwnd,
                    "Загрузка и проверка EXE…",
                    move || {
                        Reply::Saved(
                            package::download(&o).and_then(|pkg| pkg.save(&folder, &o.binary.name)),
                        )
                    },
                )?;
            }
        }
    }
    badge(hwnd);
    schedule(hwnd);
    refresh();
    Ok(())
}
pub fn complete(hwnd: HWND) -> Result<()> {
    let Some(reply) = STATE.with_borrow_mut(|s| s.pending.as_ref()?.try_recv().ok()) else {
        return Ok(());
    };
    let mut retry = None;
    let mut checked = None;
    match reply {
        Reply::Checked(cache, result) => {
            let p = settings::read(|p| p.updates.clone());
            STATE.with_borrow_mut(|s| {
                s.cache = cache;
                match result {
                    Ok(catalog) => {
                        let current = s.current.as_ref().unwrap();
                        s.offer = catalog.best(current, p.skipped.as_deref()).cloned();
                        checked = Some(catalog.latest().map(ToString::to_string));
                        s.status = if catalog.offers.is_empty() {
                            "Нет подходящих релизов для выбранного канала."
                        } else if s.offer.is_some() {
                            "Доступно обновление"
                        } else if catalog.best(current, None).is_some() {
                            "Новая версия пропущена"
                        } else {
                            "Установлена актуальная версия"
                        }
                        .into();
                        s.diagnostics = catalog.diagnostics;
                    }
                    Err(e) => {
                        s.status = e.message;
                        retry = Some(e.retry);
                    }
                }
            });
        }
        Reply::Saved(Ok(path)) => STATE.with_borrow_mut(|s| {
            s.status = format!("Проверенный файл сохранён: {}", path.display())
        }),
        Reply::Saved(Err(e)) | Reply::Downloaded(Err(e)) => STATE.with_borrow_mut(|s| s.status = e),
        Reply::Downloaded(Ok(pkg)) => {
            let version = STATE.with_borrow(|s| s.offer.as_ref().unwrap().version.clone());
            let signer = if pkg.signed {
                "Подпись издателя Lorkken проверена."
            } else {
                "Установщик без цифровой подписи. Контрольная сумма из того же репозитория не исключает его компрометацию."
            };
            let prompt = HSTRING::from(format!(
                "Установить Veyra Browser {version}?\n\n{signer}\n\nБраузер сохранит вкладки для следующего запуска и закроется. Текущие загрузки могут прерваться."
            ));
            let yes = unsafe {
                MessageBoxW(
                    Some(hwnd),
                    &prompt,
                    w!("Обновление Veyra Browser"),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                )
            } == IDYES;
            if yes {
                match session::checkpoint(hwnd, true).and_then(|_| unsafe {
                    PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))
                }) {
                    Ok(()) => STATE.with_borrow_mut(|s| s.approved = Some(pkg)),
                    Err(e) => STATE.with_borrow_mut(|s| {
                        s.status = format!("Не удалось подготовить сеанс: {e}")
                    }),
                }
            } else {
                STATE.with_borrow_mut(|s| s.status = "Установка отменена".into())
            }
        }
    }
    STATE.with_borrow_mut(|s| s.pending = None);
    if retry.is_some() || checked.is_some() {
        settings::change(|p| {
            if let Some(latest) = checked {
                p.updates.success(latest, now());
            }
            if let Some(rate_limit) = retry {
                p.updates.retry = rate_limit;
                p.updates.retry_network = if rate_limit == 0 { now() + 15 * 60 } else { 0 };
            }
            Ok(())
        })?;
    }
    badge(hwnd);
    schedule(hwnd);
    refresh();
    Ok(())
}
pub fn launch() -> Result<()> {
    if let Some(pkg) = STATE.with_borrow_mut(|s| s.approved.take()) {
        pkg.launch()?
    }
    Ok(())
}
