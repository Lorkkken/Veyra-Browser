use super::{
    address,
    chrome::{self, UI},
    content, keys, resize,
};
use crate::{
    engine::{Engine, Environment},
    navigation::HOME,
    ui::Page,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, Result},
};

// Never hold a TLS borrow across calls into WebView2, including controller Close.
thread_local! {
    static ENV:RefCell<Option<Environment>>=const{RefCell::new(None)};
    static VIEWS:RefCell<HashMap<usize,Rc<Engine>>>=RefCell::new(HashMap::new());
    static LINKS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
}
pub const OPEN_LINK: u32 = WM_APP + 2;

pub fn start(hwnd: HWND, env: Environment, url: String) -> Result<()> {
    let mode = env
        .profile()
        .and_then(|path| crate::settings::load(path.join("VeyraPreferences.json")))
        .unwrap_or_else(|e| {
            super::report(hwnd, e);
            Default::default()
        });
    chrome::theme(hwnd, mode);
    chrome::measure(hwnd)?;
    ENV.set(Some(env));
    let local = url == HOME;
    open(hwnd, usize::MAX, url)?;
    if !local {
        reveal(hwnd);
    }
    Ok(())
}
fn reveal(hwnd: HWND) {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOW);
            // Populate the entire backing surface while the controller is still hidden.
            use windows::Win32::Graphics::Gdi::*;
            let _ = RedrawWindow(
                Some(hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
            );
        }
    }
}
pub fn shutdown() {
    drop(VIEWS.take());
    drop(ENV.take());
    LINKS.take();
    UI.take();
}
pub fn active() -> Option<usize> {
    UI.with_borrow(|s| s.tabs.current().map(|p| p.id))
}
pub fn engine() -> Option<Rc<Engine>> {
    let id = active()?;
    VIEWS.with_borrow(|views| views.get(&id).cloned())
}
fn update(hwnd: HWND, id: usize, f: impl FnOnce(&mut Page)) {
    chrome::update(hwnd, |s| {
        if let Some(index) = s.tabs.index(id) {
            f(&mut s.tabs.pages[index])
        }
    });
}
fn caption(hwnd: HWND) {
    let title = UI.with_borrow(|s| {
        s.tabs
            .current()
            .map(|p| format!("{} — Veyra Browser", String::from_utf16_lossy(&p.host)))
            .unwrap_or_default()
    });
    unsafe {
        let _ = SetWindowTextW(hwnd, &HSTRING::from(title));
    }
}
fn show(hwnd: HWND) -> Result<()> {
    address::hide();
    UI.with_borrow_mut(|s| s.confirmation = false);
    caption(hwnd);
    chrome::invalidate(hwnd);
    if let Some(view) = engine() {
        resize(hwnd, &view)?;
        if UI.with_borrow(|s| s.tabs.current().is_some_and(|p| p.presentable))
            && unsafe { GetForegroundWindow() } == hwnd
        {
            let _ = view.focus();
        }
    }
    Ok(())
}
pub(super) fn environment() -> Option<Environment> {
    ENV.with_borrow(Clone::clone)
}
pub(super) fn find_engine(id: usize) -> Option<Rc<Engine>> {
    VIEWS.with_borrow(|views| views.get(&id).cloned())
}
pub(super) fn views() -> Vec<Rc<Engine>> {
    VIEWS.with_borrow(|views| views.values().cloned().collect())
}
pub fn update_theme(dark: bool) {
    let views = views();
    for view in views {
        if let Ok(url) = view.preferences_url() {
            let _ = view.background(&url, content::background());
        }
        let _ = view.update_start_page_theme(dark);
    }
}

pub fn select(hwnd: HWND, index: usize) -> Result<()> {
    if !UI.with_borrow(|s| index < s.tabs.pages.len()) {
        return Ok(());
    }
    let old = if UI.with_borrow(|s| index != s.tabs.active) {
        engine()
    } else {
        None
    };
    UI.with_borrow_mut(|s| s.tabs.active = index);
    let shown = show(hwnd);
    if let Some(old) = old {
        old.resize(Default::default(), false)?;
    }
    shown
}
pub fn close(hwnd: HWND, index: usize) -> Result<()> {
    let Some((id, current)) = UI.with_borrow_mut(|s| {
        let id = s.tabs.pages.get(index)?.id;
        let current = index == s.tabs.active;
        s.tabs.close(index);
        Some((id, current))
    }) else {
        return Ok(());
    };
    let removed = VIEWS.with_borrow_mut(|views| views.remove(&id));
    if active().is_none() {
        unsafe {
            PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
    } else if current {
        show(hwnd)?;
    } else {
        chrome::invalidate(hwnd);
    }
    if let Some(view) = removed {
        let _ = view.resize(Default::default(), false);
    }
    Ok(())
}
pub fn restore(hwnd: HWND) -> Result<()> {
    if let Some((position, url)) = UI.with_borrow_mut(|s| s.tabs.closed.pop()) {
        open(hwnd, position, url)?;
    }
    Ok(())
}
pub fn new_tab(hwnd: HWND) -> Result<()> {
    open(hwnd, usize::MAX, HOME.into())
}
pub fn link(hwnd: HWND) -> Result<()> {
    if let Some(url) = LINKS.with_borrow_mut(|q| q.pop()) {
        open(hwnd, usize::MAX, url)?;
    }
    Ok(())
}

pub fn open(hwnd: HWND, index: usize, url: String) -> Result<()> {
    let Some(env) = ENV.with_borrow(Clone::clone) else {
        return Ok(());
    };
    if let Some(old) = engine() {
        old.resize(Default::default(), false)?;
    }
    let id = UI.with_borrow_mut(|s| s.tabs.insert(index, url));
    show(hwnd)?;
    let result = env.create(content::host(), content::background(), move |result| {
        if let Err(error) = result.and_then(|view| attach(hwnd, id, view)) {
            failed(hwnd, id, error);
        }
    });
    if let Err(error) = result {
        failed(hwnd, id, error);
    }
    Ok(())
}
fn failed(hwnd: HWND, id: usize, error: windows::core::Error) {
    if let Some(index) = UI.with_borrow(|s| s.tabs.index(id)) {
        let _ = close(hwnd, index);
        super::report(hwnd, error);
    }
}
fn attach(hwnd: HWND, id: usize, view: Engine) -> Result<()> {
    let Some(url) = UI.with_borrow(|s| s.tabs.index(id).map(|i| s.tabs.pages[i].url.clone()))
    else {
        return Ok(());
    };
    view.install_internal_pages(
        || UI.with_borrow(|s| s.dark),
        move |message| super::preferences::queue(hwnd, id, message),
        move |message, panel| {
            if active() == Some(id) && !panel {
                super::download_ui::command(hwnd, message, false);
            } else if message == "ready" && !panel {
                super::download_ui::notice(hwnd);
            }
        },
    )?;
    view.downloads(move |request| super::download_ui::enqueue(hwnd, id, request))?;
    view.restrict_navigation(move |url| {
        if active() == Some(id)
            && unsafe { PostMessageW(Some(hwnd), OPEN_LINK, WPARAM(0), LPARAM(0)) }.is_ok()
        {
            LINKS.with_borrow_mut(|q| q.push(url));
        }
    })?;
    view.events(
        move |title| {
            update(hwnd, id, |p| {
                p.title = title.encode_utf16().take(256).collect()
            });
            super::preferences::capture_title(hwnd, id);
        },
        move |icon| {
            update(hwnd, id, |p| p.icon = icon);
            super::preferences::capture_icon(hwnd, id);
        },
        move |key| active() == Some(id) && keys::post(hwnd, key),
    )?;
    view.observe(
        move |url, document| {
            if let Some(view) = find_engine(id) {
                let _ = view.background(url, content::background());
            }
            update(hwnd, id, |p| p.document(url, document));
            if active() == Some(id) {
                caption(hwnd);
            }
        },
        move |back, forward| {
            update(hwnd, id, |p| {
                p.back = back;
                p.forward = forward;
            })
        },
        move |nav| update(hwnd, id, |p| p.started(nav)),
        move |nav, success| {
            let first = UI.with_borrow(|s| {
                s.tabs
                    .index(id)
                    .is_some_and(|i| !s.tabs.pages[i].presentable)
            });
            if first && active() == Some(id) {
                reveal(hwnd);
            }
            update(hwnd, id, |p| {
                p.completed(nav, success);
                p.presentable = true;
            });
            if first && active() == Some(id) {
                if let Some(view) = find_engine(id) {
                    let _ = resize(hwnd, &view);
                }
                if !address::editing()
                    && unsafe { GetForegroundWindow() } == hwnd
                    && let Some(view) = find_engine(id)
                {
                    let _ = view.focus();
                }
            }
        },
    )?;
    view.resize(super::frame::client(content::host()), false)?;
    view.navigate(&url)?;

    let view = Rc::new(view);
    if UI.with_borrow(|s| s.tabs.index(id).is_none()) {
        return Ok(());
    }
    VIEWS.with_borrow_mut(|views| views.insert(id, view.clone()));
    update(hwnd, id, |p| {
        p.ready = true;
        p.presentable = url != HOME;
    });
    if url != HOME && active() == Some(id) {
        resize(hwnd, &view)?;
    }
    if url != HOME
        && active() == Some(id)
        && !address::editing()
        && unsafe { GetForegroundWindow() } == hwnd
    {
        let _ = view.focus();
    }
    Ok(())
}
