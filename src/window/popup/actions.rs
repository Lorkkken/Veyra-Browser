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

use crate::ui::menu::Action;
use Action::*;
impl Action {
    pub(super) fn run(self, owner: HWND, middle: bool, right: bool) -> Result<()> {
        match self {
            Unavailable => Ok(()),
            Settings => pages::open(owner, usize::MAX, settings::GENERAL.into()),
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
    let rows = [
        ("Новое приватное окно", Unavailable),
        ("История", Unavailable),
        ("Загрузки", Downloads),
        ("Библиотека", Library),
        ("Диспетчер задач", Unavailable),
        ("Настройки", Settings),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (text, action))| {
        let mut row = Row::new(text, 0, action);
        row.symbol = Some(i);
        row
    })
    .collect();
    show(owner, rows, true)
}
pub fn tab(owner: HWND, i: usize) -> Result<()> {
    let restore = UI.with_borrow(|s| !s.tabs.closed.is_empty());
    show(
        owner,
        vec![
            Row::new("Новая вкладка", 0xE710, New),
            Row::new("Обновить", 0xE72C, Reload(i)),
            Row::new("Дублировать", 0xE8C8, Duplicate(i)),
            Row::new("Закрыть", 0xE8BB, Close(i)),
            Row::new(
                "Восстановить",
                0xE7A7,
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
                    if i == s.tabs.active { 0xE73E } else { 0xE774 },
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
            Row::new("Открыть в новой вкладке", 0xE8A7, VisitNew(i)),
            Row::new("Изменить закладку", 0xE70F, Edit(i)),
            Row::new("Удалить закладку", 0xE74D, Delete(i)),
        ]);
    }
    rows.extend([
        Row::new("Создать папку", 0xE8F4, Create),
        Row::new("Библиотека", 0xE734, Library),
        Row::new(
            if settings::read(|p| p.hide_bar) {
                "Показать панель"
            } else {
                "Скрыть панель"
            },
            0xE8A1,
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
            .map(|(j, b)| Row::new(&b.title, 0xE774, Visit(j)))
            .collect::<Vec<_>>()
    });
    rows.push(Row::new("Библиотека", 0xE734, Library));
    show(owner, rows, false)
}
pub fn overflow(owner: HWND) -> Result<()> {
    let visible = chrome::layout(owner).bar.len().saturating_sub(2);
    let rows = UI.with_borrow(|s| {
        settings::read(|p| {
            s.bar
                .iter()
                .skip(visible)
                .filter_map(|(button, _)| match *button {
                    Button::Mark(i) => Some(Row::new(&p.bookmarks.get(i)?.title, 0xE774, Visit(i))),
                    Button::Folder(i) => Some(Row::new(p.groups.get(i)?, 0xE838, Group(i))),
                    _ => None,
                })
                .collect()
        })
    });
    show(owner, rows, false)
}
