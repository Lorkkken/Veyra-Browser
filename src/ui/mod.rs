mod draw;
pub mod layout;
pub(crate) mod menu;
mod motion;
mod symbols;
mod vectors;
pub use draw::font_family;

use crate::theme::Mode;
pub use draw::Renderer;
use layout::Button;

#[derive(Default)]
pub struct State {
    pub mode: Mode,
    pub dark: bool,
    pub download_in_progress: bool,
    pub editing: bool,
    pub bar: Vec<(Button, f32)>,
    pub confirmation: bool,
    pub menu_open: bool,
    pub first_visible: std::cell::Cell<usize>,
    pub tabs: crate::tabs::Tabs,
    pub hovered: Option<Button>,
    pub pressed: Option<Button>,
}

#[derive(Default)]
pub struct Page {
    pub id: usize,
    pub url: String,
    pub title: Vec<u16>,
    pub icon: Option<Vec<u8>>,
    pub pending_title: bool,
    pub presentable: bool,
    pub ready: bool,
    pub back: bool,
    pub forward: bool,
    pub loading: Option<u64>,
    address: Vec<u16>,
    pub host: Vec<u16>,
    https: bool,
    success: bool,
}

impl Page {
    pub fn source(&mut self, url: &str) {
        self.url = url.into();
        // Only the visible prefix needs shaping, even for very long URLs.
        self.address.clear();
        if url == crate::new_tab::URL || crate::downloads::is_page(url) {
            let label = if url == crate::new_tab::URL {
                "Новая вкладка"
            } else {
                "Downloads"
            };
            self.host = label.encode_utf16().collect();
            self.https = false;
            return;
        }
        self.address.extend(url.encode_utf16().take(2048));
        let host = url.split_once("://").map_or("", |(_, rest)| {
            rest.split(['/', '?', '#']).next().unwrap_or_default()
        });
        self.host.clear();
        self.host.extend(host.encode_utf16().take(256));
        self.https = url.starts_with("https://") && !crate::settings::internal(url);
    }

    pub fn document(&mut self, url: &str, new_document: bool) {
        if new_document {
            self.title.clear();
            self.icon = None;
        }
        if self.url != url {
            self.pending_title = false;
        }
        self.source(url);
    }
    pub fn started(&mut self, id: u64) {
        self.loading = Some(id);
        self.success = false;
    }

    pub fn completed(&mut self, id: u64, success: bool) {
        // A superseded navigation can finish after its replacement starts.
        if self.loading == Some(id) {
            self.loading = None;
            self.success = success;
        }
    }
}

impl State {
    pub fn layout(&self, width: i32, dpi: u32) -> layout::Layout {
        let mut layout = layout::Layout::new(width, dpi, self.tabs.pages.len(), self.tabs.active);
        let last = self.tabs.pages.len().saturating_sub(layout.count);
        layout.first = self
            .first_visible
            .get()
            .clamp(layout.first, self.tabs.active.min(last));
        self.first_visible.set(layout.first);
        if !crate::settings::read(|p| p.hide_bar) {
            layout.bookmarks(&self.bar);
        }
        layout
    }

    pub fn enabled(&self, button: Button) -> bool {
        use Button::*;
        let page = self.tabs.current();
        match button {
            Back => page.is_some_and(|p| p.back),
            Forward => page.is_some_and(|p| p.forward),
            Reload => page.is_some_and(|p| p.ready),
            Security => false,
            TabList | Minimize | Maximize | Close | Menu => true,
            TabClose(_) | NewTab | Tab(_) | Address => true,
            Downloads => true,
            Mark(_) | Folder(_) | Overflow | Bar | Extensions => true,
            Star => page.is_some_and(|p| {
                p.ready
                    && p.url.starts_with("http")
                    && !crate::settings::internal(&p.url)
                    && p.url != crate::navigation::HOME
                    && !crate::downloads::is_page(&p.url)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_documents_drop_previous_metadata() {
        let mut page = Page::default();
        page.source("https://a.org/");
        page.title = vec![65];
        page.icon = Some(vec![0; crate::engine::ICON_BYTES]);
        page.document("https://a.org/#details", false);
        assert!(page.icon.is_some());
        page.document("https://b.org/", true);
        assert!(page.icon.is_none() && page.title.is_empty());
    }
    #[test]
    fn old_completions_do_not_override_new_loads() {
        let mut state = Page::default();
        state.source("https://example.org:8080/a?b#c");
        assert_eq!(String::from_utf16(&state.host).unwrap(), "example.org:8080");
        state.started(1);
        state.started(2);
        state.completed(1, true);
        assert_eq!(state.loading, Some(2));
        assert!(!state.success);
        state.completed(2, false);
        assert_eq!(state.loading, None);
        assert!(!state.success);
    }

    #[test]
    fn overflow_keeps_active_tab_visible_and_drag_targets_stable() {
        let mut state = State::default();
        for i in 0..16 {
            state.tabs.insert(i, "https://example.org/".into());
        }
        for dpi in [96, 144, 192] {
            for active in (0..16).rev().chain(0..16) {
                state.tabs.active = active;
                let layout = state.layout(760, dpi);
                assert!((layout.first..layout.first + layout.count).contains(&active));
                let tab = layout.tab_rect(active);
                let x = ((tab.left + 12.) * layout.scale) as i32;
                assert_eq!(layout.index(x), active);
                assert_eq!(
                    layout.hit(x, (20. * layout.scale) as i32),
                    Some(Button::Tab(active))
                );
            }
        }
    }
    #[test]
    fn unavailable_actions_stay_disabled() {
        use Button::*;
        let mut state = State::default();
        state.tabs.insert(0, "https://a.org/".into());
        state.tabs.pages[0].ready = true;
        for button in [Back, Forward] {
            assert!(!state.enabled(button));
        }
        for button in [Star, Extensions] {
            assert!(state.enabled(button));
        }
        assert!(state.enabled(Reload));
    }
}
