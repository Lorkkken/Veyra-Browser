use super::{Row, show};
use crate::{
    settings,
    ui::layout::Button,
    window::{
        chrome::{self, UI},
        download_ui, pages, preferences,
    },
};
use windows::{Win32::Foundation::HWND, core::Result};

use crate::ui::{menu::Action, symbols::Icon};
use Action::*;
impl Action {
    pub(super) fn run(self, owner: HWND, middle: bool, right: bool) -> Result<()> {
        match self {
            Suggestion(i) => crate::window::address::choose(owner, i),
            Unavailable => Ok(()),
            Settings => pages::open(owner, usize::MAX, settings::GENERAL.into()),
            History => pages::open(owner, usize::MAX, settings::VISITS.into()),
            Downloads => download_ui::open_page(owner),
            Library => preferences::library(owner, None),
            Create => preferences::library(owner, Some(String::new())),
            Toggle => preferences::toggle_bar(owner),
            New => pages::new_tab(owner),
            Restore => pages::restore(owner),
            Close(i) => pages::close(owner, i),
            Select(i) => pages::select(owner, i),
            Reload(i) | Duplicate(i) => {
                let Some((id, url)) =
                    UI.with_borrow(|s| s.tabs.pages.get(i).map(|p| (p.id, p.url.clone())))
                else {
                    return Ok(());
                };
                if self == Duplicate(i) {
                    pages::open(owner, i + 1, url)
                } else if let Some(view) = pages::find_engine(id) {
                    view.execute(crate::navigation::Command::Reload)
                } else {
                    Ok(())
                }
            }
            Visit(i) if right => bookmarks(owner, Some(Button::Mark(i))),
            Visit(i) | VisitNew(i) => {
                preferences::open_mark(owner, i, middle || self == VisitNew(i))
            }
            Group(i) => folder(owner, i),
            Edit(i) | Delete(i) => {
                let Some(url) = settings::read(|p| p.bookmarks.get(i).map(|b| b.url.clone()))
                else {
                    return Ok(());
                };
                if self == Edit(i) {
                    return preferences::library(owner, Some(url));
                }
                settings::change(|p| p.edit(Some(url), None))?;
                preferences::changed(owner)
            }
        }
    }
}

pub fn main_menu(owner: HWND) -> Result<()> {
    if UI.with_borrow(|s| s.menu_open) {
        super::dismiss();
        return Ok(());
    }
    let rows = vec![
        Row::new("Новое приватное окно", Icon::Private, Unavailable),
        Row::new("История", Icon::History, History),
        Row::new("Загрузки", Icon::Download, Downloads),
        Row::new("Библиотека", Icon::Library, Library),
        Row::new("Диспетчер задач", Icon::Cpu, Unavailable),
        Row::new("Настройки", Icon::Settings, Settings),
    ];
    show(owner, rows, true)
}
pub fn tab(owner: HWND, i: usize) -> Result<()> {
    let restore = UI.with_borrow(|s| !s.tabs.closed.is_empty());
    show(
        owner,
        vec![
            Row::new("Новая вкладка", Icon::Plus, New),
            Row::new("Обновить", Icon::Reload, Reload(i)),
            Row::new("Дублировать", Icon::Copy, Duplicate(i)),
            Row::new("Закрыть", Icon::Close, Close(i)),
            Row::new(
                "Восстановить",
                Icon::Restore,
                if restore { Restore } else { Unavailable },
            ),
        ],
        false,
    )
}
pub fn tabs(owner: HWND) -> Result<()> {
    let rows = UI.with_borrow(|s| {
        s.tabs
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let text = if p.title.is_empty() {
                    &p.host
                } else {
                    &p.title
                };
                Row::new(
                    &String::from_utf16_lossy(text),
                    if i == s.tabs.active {
                        Icon::Check
                    } else {
                        Icon::Globe
                    },
                    Select(i),
                )
            })
            .collect()
    });
    show(owner, rows, false)
}
pub fn bookmarks(owner: HWND, hit: Option<Button>) -> Result<()> {
    let mut rows = Vec::new();
    if let Some(Button::Mark(i)) = hit {
        rows.extend([
            Row::new("Открыть в новой вкладке", Icon::External, VisitNew(i)),
            Row::new("Изменить закладку", Icon::Pencil, Edit(i)),
            Row::new("Удалить закладку", Icon::Trash, Delete(i)),
        ]);
    }
    rows.extend([
        Row::new("Создать папку", Icon::NewFolder, Create),
        Row::new("Библиотека", Icon::Library, Library),
        Row::new(
            if settings::read(|p| p.hide_bar) {
                "Показать панель"
            } else {
                "Скрыть панель"
            },
            Icon::Panel,
            Toggle,
        ),
    ]);
    show(owner, rows, false)
}
pub fn folder(owner: HWND, i: usize) -> Result<()> {
    let mut rows = settings::read(|p| {
        p.bookmarks
            .iter()
            .enumerate()
            .filter(|(_, b)| p.groups.get(i) == Some(&b.group))
            .map(|(j, b)| Row::new(&b.title, Icon::Globe, Visit(j)))
            .collect::<Vec<_>>()
    });
    if rows.is_empty() {
        rows.push(Row::new("Нет закладок", Icon::Folder, Unavailable));
    }
    super::show_at(owner, rows, false, Some(i))
}
pub fn overflow(owner: HWND) -> Result<()> {
    let visible = chrome::layout(owner).bar.len().saturating_sub(2);
    let rows = UI.with_borrow(|s| {
        settings::read(|p| {
            s.bar
                .iter()
                .skip(visible)
                .filter_map(|(button, _)| match *button {
                    Button::Mark(i) => {
                        Some(Row::new(&p.bookmarks.get(i)?.title, Icon::Globe, Visit(i)))
                    }
                    Button::Folder(i) => Some(Row::new(p.groups.get(i)?, Icon::Folder, Group(i))),
                    _ => None,
                })
                .collect()
        })
    });
    show(owner, rows, false)
}
