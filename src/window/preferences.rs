use super::{
    chrome::{self, UI},
    pages,
};
use crate::{
    downloads::paths,
    navigation,
    settings::{self, Bookmark, Search},
    theme::Mode,
};
use serde::Deserialize;
use std::{cell::RefCell, collections::VecDeque};
use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{Error, HSTRING, Result, w},
};

pub const COMMAND: u32 = WM_APP + 7;
#[derive(Deserialize)]
#[serde(tag = "action")]
enum Action {
    Ready,
    Visits {
        offset: usize,
    },
    Update {
        command: super::updater::Command,
    },
    Group {
        name: String,
    },
    RenameGroup {
        old: String,
        name: String,
    },
    AskDownload {
        enabled: bool,
    },
    RemoveGroup {
        name: String,
    },
    Reorder {
        from: usize,
        to: usize,
    },
    Bar,
    Theme {
        mode: Mode,
    },
    Provider {
        search: Search,
        custom: String,
    },
    Startup {
        restore: bool,
    },
    Home {
        home: crate::home::Home,
        image: Option<String>,
        serial: u64,
        immediate: bool,
    },
    ResetHome,
    Suggestions {
        enabled: bool,
    },
    Forget,
    Folder,
    Reset,
    Edit {
        old: Option<String>,
        item: Option<Bookmark>,
    },
    Clear {
        options: crate::privacy::Clear,
    },
    Import {
        command: super::importer_ui::Command,
    },
    CheckDefault {
        enabled: bool,
    },
    DefaultBrowser {
        open: bool,
    },
    Permission {
        origin: String,
        kind: String,
        state: String,
    },
    Install,
    Extension {
        id: String,
        enabled: Option<bool>,
    },
}
impl Action {
    fn allowed(&self, url: &str) -> bool {
        match self {
            Self::Visits { .. } => url == settings::VISITS,
            Self::Ready => settings::internal(url),
            Self::Edit { .. }
            | Self::Group { .. }
            | Self::RenameGroup { .. }
            | Self::RemoveGroup { .. }
            | Self::Reorder { .. }
            | Self::Bar => url == settings::BOOKMARKS,
            Self::Install | Self::Extension { .. } => url == settings::EXTENSIONS,
            Self::Clear { .. } | Self::Permission { .. } => url == settings::PRIVACY,
            _ => url == settings::GENERAL,
        }
    }
}
thread_local! {static QUEUE:RefCell<VecDeque<(usize,Action)>>=const{RefCell::new(VecDeque::new())};}
pub const HOME_TIMER: usize = 98;
struct PendingHome {
    id: usize,
    home: crate::home::Home,
    image: Option<String>,
    serial: u64,
}
thread_local! {static HOME:RefCell<Option<PendingHome>>=const{RefCell::new(None)};}

// The native timer survives tab switches and closing the originating WebView.
pub fn commit_home(hwnd: HWND) -> Result<()> {
    unsafe {
        let _ = KillTimer(Some(hwnd), HOME_TIMER);
    }
    let Some(change) = HOME.take() else {
        return Ok(());
    };
    let PendingHome {
        id,
        home,
        image,
        serial,
    } = change;
    settings::change(|p| {
        if !home.image {
            p.image = Default::default()
        } else if let Some(data) = image {
            p.image = std::sync::Arc::new(data)
        } else if p.image.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        p.home = home;
        Ok(())
    })?;
    if let Some(view) = pages::find_engine(id)
        && view.preferences_url()? == settings::GENERAL
    {
        view.publish_preferences(&serde_json::json!({"homeSaved":serial}))?;
    }
    update_home()
}
pub fn queue(hwnd: HWND, id: usize, source: &str, message: &str) {
    if let Ok(action) = serde_json::from_str::<Action>(message)
        && action.allowed(source)
        && (matches!(action, Action::Ready) || pages::active() == Some(id))
    {
        if let Action::Home {
            home,
            image,
            serial,
            immediate,
        } = action
        {
            if !home.valid()
                || image
                    .as_deref()
                    .is_some_and(|s| !crate::home::valid_image(s))
            {
                super::report(
                    hwnd,
                    Error::new(E_INVALIDARG, "Проверьте параметры главной страницы."),
                );
                return;
            }
            let previous = HOME.take();
            let image = image.or_else(|| {
                previous
                    .filter(|p| p.id == id && home.image)
                    .and_then(|p| p.image)
            });
            HOME.set(Some(PendingHome {
                id,
                home,
                image,
                serial,
            }));
            let delay = if immediate { 1 } else { 250 };
            if unsafe { SetTimer(Some(hwnd), HOME_TIMER, delay, None) } == 0
                && let Err(e) = commit_home(hwnd)
            {
                super::report(hwnd, e)
            }
            return;
        }
        if matches!(action, Action::ResetHome) {
            HOME.set(None)
        }
        QUEUE.with_borrow_mut(|q| q.push_back((id, action)));
        if let Err(e) = unsafe { PostMessageW(Some(hwnd), COMMAND, WPARAM(0), LPARAM(0)) } {
            QUEUE.with_borrow_mut(|q| q.pop_back());
            super::report(hwnd, e)
        }
    }
}
fn update_home() -> Result<()> {
    for view in pages::views() {
        view.update_home()?;
    }
    Ok(())
}
fn visit_page(p: &settings::Preferences, offset: usize) -> serde_json::Value {
    let entries = p
        .visits
        .iter()
        .rev()
        .skip(offset)
        .take(50)
        .collect::<Vec<_>>();
    serde_json::json!({"entries":entries,"offset":offset,"total":p.visits.len()})
}
thread_local! {static UPDATE_PAGE:std::cell::Cell<Option<usize>>=const{std::cell::Cell::new(None)};}
pub fn updates(hwnd: HWND) -> Result<()> {
    pages::open(hwnd, usize::MAX, settings::GENERAL.into())?;
    UPDATE_PAGE.set(pages::active());
    Ok(())
}
pub fn refresh() {
    let scheme = UI.with_borrow(|s| s.scheme);
    for view in pages::views() {
        let Ok(url) = view.preferences_url() else {
            continue;
        };
        if !settings::internal(&url) {
            continue;
        }
        let runtime = if url == settings::ABOUT {
            pages::environment().and_then(|env| env.version().ok())
        } else {
            None
        };
        let prefs = settings::read(|p| match url.as_str() {
            settings::VISITS => serde_json::json!({"visitPage":visit_page(p,0)}),
            settings::ABOUT => {
                serde_json::json!({"version":concat!("v.",env!("CARGO_PKG_VERSION"),"-stable"),"author":env!("CARGO_PKG_AUTHORS"),"engine":runtime,"description":env!("CARGO_PKG_DESCRIPTION")})
            }
            settings::BOOKMARKS => {
                let items = p
                    .bookmarks
                    .iter()
                    .map(|b| serde_json::json!({"title":b.title,"url":b.url,"group":b.group}))
                    .collect::<Vec<_>>();
                serde_json::json!({"bookmarks":items,"groups":p.groups,"hidden":p.hide_bar})
            }
            settings::GENERAL => {
                serde_json::json!({"updates":super::updater::model(&p.updates),"mode":p.mode,"search":p.search,"checkDefault":!p.hide_default_prompt,"askDownload":p.ask_download,"folder":p.folder,"custom":p.custom,"restore":p.session.is_some(),"home":p.home,"suggestions":p.suggestions})
            }
            _ => serde_json::json!({}),
        });
        let _ = view.publish_preferences(&serde_json::json!({"prefs":prefs,"theme":scheme.name()}));
    }
}
pub fn mode(hwnd: HWND, mode: Mode) -> Result<()> {
    settings::change(|p| {
        p.mode = mode;
        Ok(())
    })?;
    chrome::theme(hwnd, mode);
    Ok(())
}
pub const TOAST: usize = 74;
thread_local! {static EDIT:RefCell<Option<(usize,String)>>=const{RefCell::new(None)};}
pub fn library(hwnd: HWND, target: Option<String>) -> Result<()> {
    let existing = UI.with_borrow(|s| {
        s.tabs
            .pages
            .iter()
            .position(|p| p.url == settings::BOOKMARKS)
    });
    if let Some(index) = existing {
        pages::select(hwnd, index)?;
    } else {
        pages::open(hwnd, usize::MAX, settings::BOOKMARKS.into())?;
    }
    if let (Some(id), Some(target)) = (pages::active(), target) {
        EDIT.set(Some((id, target)));
        if existing.is_some() {
            focus_editor(id)?;
        }
    }
    Ok(())
}
fn focus_editor(id: usize) -> Result<()> {
    if EDIT.with_borrow(|e| e.as_ref().is_some_and(|(key, _)| *key == id))
        && let Some(view) = pages::find_engine(id)
        && view.preferences_url()? == settings::BOOKMARKS
        && let Some((_, target)) = EDIT.take()
    {
        view.publish_preferences(&serde_json::json!({"edit":target}))?;
    }
    Ok(())
}
pub fn changed(hwnd: HWND) -> Result<()> {
    chrome::measure(hwnd)?;
    refresh();
    Ok(())
}
pub fn toggle_bar(hwnd: HWND) -> Result<()> {
    settings::change(|p| {
        p.hide_bar = !p.hide_bar;
        Ok(())
    })?;
    super::layout(hwnd);
    refresh();
    Ok(())
}
pub fn open_mark(hwnd: HWND, i: usize, new: bool) -> Result<()> {
    let Some(url) = settings::read(|p| p.bookmarks.get(i).map(|b| b.url.clone())) else {
        return Ok(());
    };
    if !new && let Some(view) = pages::engine() {
        return view.navigate(&url);
    }
    pages::open(hwnd, usize::MAX, url)
}
pub fn drop_mark(hwnd: HWND, from: usize, hit: Option<crate::ui::layout::Button>) -> Result<()> {
    use crate::ui::layout::Button::*;
    let Some(target @ (Mark(_) | Folder(_) | Bar | Overflow)) = hit else {
        return Ok(());
    };
    settings::change(|p| match target {
        Mark(to) => p.reorder(from, to),
        Folder(i) => {
            let name = p.groups.get(i).ok_or(E_INVALIDARG)?.clone();
            p.bookmarks.get_mut(from).ok_or(E_INVALIDARG)?.group = name;
            Ok(())
        }
        _ => p.reorder(from, p.bookmarks.len()),
    })?;
    changed(hwnd)
}
pub fn capture_title(hwnd: HWND, id: usize) {
    let Some((url, title)) = UI.with_borrow_mut(|s| {
        let i = s.tabs.index(id)?;
        let p = &mut s.tabs.pages[i];
        if p.title.is_empty() || !std::mem::take(&mut p.pending_title) {
            return None;
        }
        Some((p.url.clone(), String::from_utf16_lossy(&p.title)))
    }) else {
        return;
    };
    // Only replace the temporary URL label. Preserve user edits made during loading.
    if settings::read(|p| p.bookmarks.iter().any(|b| b.url == url && b.title == url))
        && let Err(e) = settings::change(|p| {
            if let Some(b) = p.bookmarks.iter_mut().find(|b| b.url == url) {
                b.title = title;
            }
            Ok(())
        })
        .and_then(|_| changed(hwnd))
    {
        super::report(hwnd, e)
    }
}
pub fn capture_icon(hwnd: HWND, id: usize) {
    let Some((url, original, icon)) = UI.with_borrow(|s| {
        let p = &s.tabs.pages[s.tabs.index(id)?];
        let data = p.icon.as_ref()?;
        settings::read(|prefs| {
            prefs.bookmarks.iter().any(|b| {
                (b.url == p.url || Some(&b.url) == p.redirected_from.as_ref()) && b.icon != *data
            })
        })
        .then(|| (p.url.clone(), p.redirected_from.clone(), data.clone()))
    }) else {
        return;
    };
    if let Err(e) = settings::change(|p| {
        for b in p
            .bookmarks
            .iter_mut()
            .filter(|b| b.url == url || Some(&b.url) == original.as_ref())
        {
            b.icon.clone_from(&icon);
        }
        Ok(())
    }) {
        super::report(hwnd, e)
    }
}
pub fn star(hwnd: HWND) -> Result<()> {
    super::address::hide();
    let Some(b) = UI.with_borrow(|s| {
        s.tabs.current().map(|p| Bookmark {
            title: String::from_utf16_lossy(&p.title),
            url: p.url.clone(),
            icon: p.icon.clone().unwrap_or_default(),
            group: String::new(),
        })
    }) else {
        return Ok(());
    };
    if let Some(index) = settings::read(|p| p.bookmarks.iter().position(|item| item.url == b.url)) {
        return super::popup::bookmarks(hwnd, Some(crate::ui::layout::Button::Mark(index)));
    }
    let pending = b.title.is_empty();
    settings::change(|p| p.edit(None, Some(b)))?;
    UI.with_borrow_mut(|s| {
        if let Some(page) = s.tabs.pages.get_mut(s.tabs.active) {
            page.pending_title = pending;
        }
    });
    if unsafe { SetTimer(Some(hwnd), TOAST, 1700, None) } != 0 {
        chrome::update(hwnd, |s| s.confirmation = true);
    }
    changed(hwnd)
}
fn confirm(hwnd: HWND, text: String) -> bool {
    unsafe {
        MessageBoxW(
            Some(hwnd),
            &HSTRING::from(text),
            w!("Veyra Browser"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}
fn valid_origin(origin: &str) -> bool {
    navigation::is_web_url(origin)
        && origin
            .split_once("://")
            .is_some_and(|(_, host)| !host.contains(['/', '?', '#', '%']))
}
pub fn run(hwnd: HWND) -> Result<()> {
    let Some((id, action)) = QUEUE.with_borrow_mut(VecDeque::pop_front) else {
        return Ok(());
    };
    if matches!(action, Action::Ready) {
        commit_home(hwnd)?;
        refresh();
        if let Some(view) = pages::find_engine(id)
            && view.preferences_url()? == settings::GENERAL
        {
            let image = settings::read(|p| p.image.clone());
            let show_updates = UPDATE_PAGE.get() == Some(id);
            if show_updates {
                UPDATE_PAGE.take();
            }
            view.publish_preferences(
                &serde_json::json!({"image":*image,"showUpdates":show_updates}),
            )?;
        }
        focus_editor(id)?;
        for view in pages::views() {
            let result = match view.preferences_url()?.as_str() {
                settings::PRIVACY => view.permissions(),
                settings::EXTENSIONS => view.extensions(None),
                _ => continue,
            };
            if let Err(e) = result {
                view.publish_preferences(
                    &serde_json::json!({"error":format!("Profile API unavailable: {e}")}),
                )?
            }
        }
        return Ok(());
    }
    if pages::active() != Some(id) {
        return Ok(());
    }
    let Some(view) = pages::engine() else {
        return Ok(());
    };
    let url = view.preferences_url()?;
    if !action.allowed(&url) {
        return Ok(());
    }
    match action {
        Action::Ready => {}
        Action::Visits { offset } => {
            return view.publish_preferences(
                &serde_json::json!({"visitPage":settings::read(|p|visit_page(p,offset))}),
            );
        }
        Action::Update { command } => return super::updater::run(hwnd, command),
        Action::Theme { mode: m } => return mode(hwnd, m),
        Action::Provider { search, custom } => {
            if matches!(search, Search::Custom) && !navigation::valid_template(&custom) {
                return view.publish_preferences(&serde_json::json!({"error":"Проверьте HTTPS-шаблон с одним %s после имени сайта."}));
            }
            settings::change(|p| {
                if matches!(search, Search::Custom) {
                    p.custom = custom;
                }
                p.search = search;
                Ok(())
            })?;
        }
        Action::Startup { restore } => {
            settings::change(|p| {
                p.session = restore.then(Default::default);
                Ok(())
            })?;
            super::session::save(hwnd);
        }
        Action::Home { .. } => unreachable!("Home edits are coalesced before dispatch"),
        Action::ResetHome => {
            settings::change(|p| {
                p.home = Default::default();
                p.image = Default::default();
                Ok(())
            })?;
            view.publish_preferences(
                &serde_json::json!({"resetHome":crate::home::Home::default()}),
            )?;
            return update_home();
        }
        Action::Suggestions { enabled } => {
            settings::change(|p| {
                p.suggestions = enabled;
                if !enabled {
                    p.history = Default::default()
                }
                Ok(())
            })?;
            update_home()?;
        }
        Action::Forget => {
            crate::suggestions::forget(None)?;
            view.publish_preferences(&serde_json::json!({"forgotten":true}))?;
        }
        Action::AskDownload { enabled } => settings::change(|p| {
            p.ask_download = enabled;
            Ok(())
        })?,
        Action::Folder => {
            if let Some(folder) = paths::folder(hwnd)? {
                settings::change(|p| {
                    p.folder = Some(folder);
                    Ok(())
                })?
            }
        }
        Action::Reset => settings::change(|p| {
            p.folder = None;
            Ok(())
        })?,
        Action::Bar => return toggle_bar(hwnd),
        Action::Group { name } => {
            settings::change(|p| p.add_group(name))?;
            return changed(hwnd);
        }
        Action::RenameGroup { old, name } => {
            settings::change(|p| p.rename_group(&old, name))?;
            return changed(hwnd);
        }
        Action::RemoveGroup { name } => {
            settings::change(|p| {
                p.groups.retain(|g| g != &name);
                for b in &mut p.bookmarks {
                    if b.group == name {
                        b.group.clear();
                    }
                }
                Ok(())
            })?;
            return changed(hwnd);
        }
        Action::Reorder { from, to } => {
            settings::change(|p| p.reorder(from, to))?;
            return changed(hwnd);
        }
        Action::Edit { old, mut item } => {
            if let Some(b) = &mut item {
                b.icon.clear();
            }
            settings::change(|p| p.edit(old, item))?;
            return changed(hwnd);
        }
        Action::Import { command } => return super::importer_ui::run(hwnd, id, command),
        Action::CheckDefault { enabled } => return super::default_prompt::enable(hwnd, enabled),
        Action::DefaultBrowser { open } => {
            return if open {
                super::default_prompt::open(hwnd)
            } else {
                super::default_prompt::check(hwnd)
            };
        }
        Action::Clear { options } => {
            if let Some(text) = options.description()
                && confirm(hwnd, text)
            {
                return view.clear(hwnd, options);
            }
        }
        Action::Permission {
            origin,
            kind,
            state,
        } => {
            let origin = origin.trim_end_matches('/');
            if !valid_origin(origin) {
                return Err(E_INVALIDARG.into());
            }
            if confirm(hwnd, format!("Change {kind} for {origin} to {state}?")) {
                return view.permission(origin, &kind, &state);
            }
        }
        Action::Install => {
            if let Some(path) = paths::folder(hwnd)?
                && confirm(
                    hwnd,
                    format!(
                        "Install unpacked extension from {}? Only install trusted code. Extensions may read or change pages and private data.",
                        path.display()
                    ),
                )
            {
                return view.install(&path);
            }
        }
        Action::Extension { id, enabled } => {
            if confirm(
                hwnd,
                format!(
                    "{} extension {id}?",
                    match enabled {
                        Some(true) => "Enable",
                        Some(false) => "Disable",
                        None => "Remove",
                    }
                ),
            ) {
                return view.extensions(Some((id, enabled)));
            }
        }
    }
    refresh();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn privileged_actions_are_page_scoped() {
        let edit = Action::Edit {
            old: None,
            item: None,
        };
        assert!(Action::Ready.allowed(settings::ABOUT));
        let theme = Action::Theme { mode: Mode::Veyra };
        assert!(theme.allowed(settings::GENERAL));
        assert!(!theme.allowed(settings::PRIVACY));
        let clear = Action::Clear {
            options: Default::default(),
        };
        assert!(!clear.allowed(settings::GENERAL));
        assert!(clear.allowed(settings::PRIVACY));
        assert!(!Action::Install.allowed(settings::ABOUT));
        assert!(!edit.allowed(settings::ABOUT));
        assert!(edit.allowed(settings::BOOKMARKS));
        assert!(!edit.allowed(settings::GENERAL));
        assert!(Action::Install.allowed(settings::EXTENSIONS));
        assert!(!Action::Install.allowed(settings::BOOKMARKS));
        assert!(!Action::Folder.allowed("https://settings.veyra.invalid.evil.example/"));
    }
    #[test]
    fn permission_scope() {
        let _apartment = crate::app::Apartment::init().unwrap();
        assert!(valid_origin("https://example.org:8080"));
        for s in [
            "https://a.org/path",
            "https://a.org?foo",
            "file:///test",
            "https://a@b.org",
        ] {
            assert!(!valid_origin(s))
        }
    }
}
