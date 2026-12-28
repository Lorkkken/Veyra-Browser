mod writer;
use crate::{downloads::paths::local_path, navigation, theme::Mode};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, fs, path::PathBuf, sync::Arc};
use windows::{
    Win32::Foundation::{E_FAIL, E_INVALIDARG},
    core::{Error, Result},
};
type ArcVisits = Arc<Vec<(String, i64)>>;
pub use writer::{WRITE_ERROR, flush, writer_window};

pub const GENERAL: &str = "https://settings.veyra.invalid/";
pub const VISITS: &str = "https://settings.veyra.invalid/visits";
pub const PRIVACY: &str = "https://settings.veyra.invalid/privacy";
pub const ABOUT: &str = "https://settings.veyra.invalid/about";
pub const BOOKMARKS: &str = "https://settings.veyra.invalid/bookmarks";
pub const EXTENSIONS: &str = "https://settings.veyra.invalid/extensions";
pub fn internal(url: &str) -> bool {
    matches!(
        url,
        GENERAL | VISITS | PRIVACY | BOOKMARKS | EXTENSIONS | ABOUT
    )
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
pub enum Search {
    #[default]
    Google,
    Bing,
    DuckDuckGo,
    Yandex,
    Brave,
    Custom,
}
impl Search {
    pub fn template(self, custom: &str) -> &str {
        match self {
            Self::Yandex => "https://yandex.ru/search/?text=%s",
            Self::Brave => "https://search.brave.com/search?q=%s",
            Self::Custom => custom,
            Self::Google => "https://www.google.com/search?q=%s",
            Self::Bing => "https://www.bing.com/search?q=%s",
            Self::DuckDuckGo => "https://duckduckgo.com/?q=%s",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub group: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub icon: Vec<u8>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub mode: Mode,
    pub updates: crate::updates::Preferences,
    pub resume_once: bool,
    pub search: Search,
    pub custom: String,
    pub session: Option<crate::window::session::SessionManager>,
    pub home: crate::home::Home,
    #[serde(skip)]
    pub image: Arc<String>,
    pub suggestions: bool,
    pub history: crate::suggestions::SearchSuggestionProvider,
    pub folder: Option<PathBuf>,
    pub ask_download: bool,
    pub hide_default_prompt: bool,
    pub hide_bar: bool,
    pub groups: Vec<String>,
    pub visits: ArcVisits,
    pub bookmarks: Vec<Bookmark>,
}
impl Preferences {
    pub fn add_group(&mut self, group: String) -> Result<()> {
        let group = group.trim();
        if group.is_empty()
            || group.len() > 256
            || group.chars().any(char::is_control)
            || self.groups.iter().any(|g| g == group)
        {
            return Err(Error::new(E_INVALIDARG, "Invalid or duplicate folder."));
        }
        self.groups.push(group.into());
        Ok(())
    }
    pub fn rename_group(&mut self, old: &str, name: String) -> Result<()> {
        let index = self
            .groups
            .iter()
            .position(|g| g == old)
            .ok_or(E_INVALIDARG)?;
        if old == name.trim() {
            return Ok(());
        }
        self.add_group(name)?;
        self.groups[index] = self.groups.pop().expect("group just added");
        for bookmark in &mut self.bookmarks {
            if bookmark.group == old {
                bookmark.group.clone_from(&self.groups[index]);
            }
        }
        Ok(())
    }
    pub fn reorder(&mut self, from: usize, to: usize) -> Result<()> {
        if from >= self.bookmarks.len() || to > self.bookmarks.len() {
            return Err(E_INVALIDARG.into());
        }
        let b = self.bookmarks.remove(from);
        self.bookmarks.insert(to.min(self.bookmarks.len()), b);
        Ok(())
    }
    pub fn edit(&mut self, old: Option<String>, item: Option<Bookmark>) -> Result<()> {
        let index = old
            .map(|url| {
                self.bookmarks
                    .iter()
                    .position(|b| b.url == url)
                    .ok_or(E_INVALIDARG)
            })
            .transpose()?;
        if let Some(mut b) = item {
            if !navigation::is_web_url(&b.url)
                || b.url.len() > 16384
                || b.title.len() > 2048
                || (!b.group.is_empty() && !self.groups.contains(&b.group))
                || (!b.icon.is_empty() && b.icon.len() != crate::engine::ICON_BYTES)
                || self
                    .bookmarks
                    .iter()
                    .enumerate()
                    .any(|(i, x)| Some(i) != index && x.url == b.url)
            {
                return Err(Error::new(E_INVALIDARG, "Invalid or duplicate bookmark."));
            }
            if b.title.trim().is_empty() {
                b.title = b.url.clone()
            }
            if let Some(i) = index {
                if self.bookmarks[i].url == b.url {
                    b.icon = std::mem::take(&mut self.bookmarks[i].icon);
                }
                self.bookmarks[i] = b
            } else {
                self.bookmarks.insert(0, b)
            }
        } else if let Some(i) = index {
            self.bookmarks.remove(i);
        }
        Ok(())
    }
}
thread_local! {
static DATA:RefCell<(Option<PathBuf>,Arc<Preferences>)>=RefCell::default();
}
pub fn read<T>(f: impl FnOnce(&Preferences) -> T) -> T {
    DATA.with_borrow(|d| f(&d.1))
}
pub fn marked(url: &str) -> bool {
    read(|p| p.bookmarks.iter().any(|b| b.url == url))
}
fn failure(e: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, format!("Veyra preferences: {e}"))
}
pub fn load(path: PathBuf) -> Result<Mode> {
    flush()?;
    let mut prefs: Preferences = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(failure)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Preferences::default(),
        Err(e) => return Err(failure(e)),
    };
    if !prefs.home.valid() {
        prefs.home = Default::default();
    }
    if prefs.home.image {
        let file = path.with_file_name("VeyraBackground.txt");
        if let Ok(data) = fs::read_to_string(file)
            && crate::home::valid_image(&data)
        {
            prefs.image = Arc::new(data);
        } else {
            prefs.home.image = false;
        }
    }
    if !navigation::valid_template(&prefs.custom) {
        prefs.custom.clear();
        if matches!(prefs.search, Search::Custom) {
            prefs.search = Search::Google
        }
    }
    if !prefs.suggestions {
        prefs.history = Default::default();
    }
    prefs.folder = prefs.folder.filter(|p| local_path(p));
    Arc::make_mut(&mut prefs.visits).retain(|(url, _)| navigation::is_web_url(url));
    prefs.bookmarks.retain(|b| navigation::is_web_url(&b.url));
    for item in &mut prefs.bookmarks {
        if item.icon.len() != crate::engine::ICON_BYTES {
            item.icon.clear();
        }
        if !prefs.groups.contains(&item.group) {
            item.group.clear();
        }
    }
    let mode = prefs.mode;
    DATA.set((Some(path), Arc::new(prefs)));
    Ok(mode)
}
// Publish an imported snapshot only after the atomic replacement succeeds.
pub fn transaction(f: impl FnOnce(&mut Preferences) -> Result<()>) -> Result<()> {
    flush()?;
    DATA.with_borrow_mut(|(path, prefs)| {
        let path = path
            .as_ref()
            .ok_or_else(|| failure("storage unavailable"))?;
        let mut next = (**prefs).clone();
        f(&mut next)?;
        let next = Arc::new(next);
        writer::submit(path, next.clone(), prefs.image.clone())?;
        writer::flush()?;
        *prefs = next;
        Ok(())
    })
}
pub fn change(f: impl FnOnce(&mut Preferences) -> Result<()>) -> Result<()> {
    DATA.with_borrow_mut(|(path, prefs)| {
        let path = path
            .as_ref()
            .ok_or_else(|| failure("storage unavailable"))?;
        let mut next = (**prefs).clone();
        f(&mut next)?;
        let next = Arc::new(next);
        writer::submit(path, next.clone(), prefs.image.clone())?;
        *prefs = next;
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_after_interrupted_checkpoint() {
        let _apt = crate::app::Apartment::init().unwrap();
        let dir = std::env::temp_dir().join(format!(
            "veyra-recovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("VeyraPreferences.json");
        load(path.clone()).unwrap();
        change(|p| {
            p.search = Search::Custom;
            p.custom = "https://example.org/find?q=%s&lang=ru".into();
            p.session = Some(
                serde_json::from_str(r#"{"urls":["https://a.org/","https://b.org/"],"active":1}"#)
                    .unwrap(),
            );
            p.suggestions = true;
            p.home.image = true;
            p.image = Arc::new(
                "data:image/webp;base64,UklGRiIAAABXRUJQVlA4IBYAAAAwAQCdASoBAAEADsD+JaQAA3AAAAAA"
                    .into(),
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(
            navigation::resolve("a & б").unwrap(),
            "https://example.org/find?q=a%20%26%20%D0%B1&lang=ru"
        );
        flush().unwrap();
        let interrupted = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&interrupted, b"{").unwrap();
        load(path.clone()).unwrap();
        read(|p| {
            assert_eq!(serde_json::to_value(&p.session).unwrap()["active"], 1);
            assert!(p.home.image && !p.image.is_empty());
        });
        assert_eq!(crate::suggestions::suggest("a &"), vec!["a & б"]);
        crate::suggestions::forget(Some("a & б")).unwrap();
        change(|p| {
            p.home = Default::default();
            p.image = Default::default();
            Ok(())
        })
        .unwrap();
        load(path.clone()).unwrap();
        assert!(crate::suggestions::suggest("a &").is_empty());
        assert!(!dir.join("VeyraBackground.txt").exists());
        DATA.set((None, Arc::default()));
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn persisted_search_and_theme() {
        let path = std::env::temp_dir().join(format!(
            "veyra-test-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        load(path.clone()).unwrap();
        change(|p| {
            p.search = Search::DuckDuckGo;
            Ok(())
        })
        .unwrap();
        for mode in [Mode::Dark, Mode::Veyra, Mode::Light, Mode::System] {
            change(|p| {
                p.mode = mode;
                Ok(())
            })
            .unwrap();
            assert!(load(path.clone()).unwrap() == mode);
        }
        assert_eq!(
            navigation::resolve("a b").unwrap(),
            "https://duckduckgo.com/?q=a%20b"
        );
        std::fs::remove_file(path).unwrap();
        DATA.set((None, Arc::default()));
    }
    #[test]
    fn old_bookmarks_and_group_order_survive_queued_writes() {
        let _apartment = crate::app::Apartment::init().unwrap();
        let path = std::env::temp_dir().join(format!(
            "veyra-old-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::write(
            &path,
            br#"{"bookmarks":[{"title":"Site","url":"https://test.org/"}]}"#,
        )
        .unwrap();
        load(path.clone()).unwrap();
        assert!(read(|p| !p.hide_bar && p.bookmarks[0].icon.is_empty()));
        change(|p| {
            p.add_group("Tools".into())?;
            p.bookmarks[0].group = "Tools".into();
            p.edit(
                None,
                Some(Bookmark {
                    title: "Home".into(),
                    url: "https://site.org/".into(),
                    group: String::new(),
                    icon: vec![17; crate::engine::ICON_BYTES],
                }),
            )
        })
        .unwrap();
        assert!(change(|p| p.add_group(" Tools ".into())).is_err());
        assert!(change(|p| p.reorder(100, 0)).is_err());
        change(|p| {
            p.hide_bar = true;
            p.reorder(0, 1)
        })
        .unwrap();
        load(path.clone()).unwrap();
        read(|p| {
            assert!(p.hide_bar);
            assert_eq!(p.bookmarks[0].group, "Tools");
            assert_eq!(p.bookmarks[1].icon, vec![17; crate::engine::ICON_BYTES]);
        });
        fs::remove_file(path).unwrap();
        DATA.set((None, Arc::default()));
    }
    #[test]
    fn bookmark_changes() {
        let _apartment = crate::app::Apartment::init().unwrap();
        let mut p = Preferences::default();
        let b = |url: &str| {
            Some(Bookmark {
                title: String::new(),
                url: url.into(),
                group: String::new(),
                icon: Vec::new(),
            })
        };
        let a = "https://example.org/";
        assert!(p.edit(None, b("javascript:alert(1)")).is_err());
        p.edit(None, b(a)).unwrap();
        assert!(p.edit(None, b(a)).is_err());
        p.edit(Some(a.into()), b("https://example.com/")).unwrap();
        let mut restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(restored.bookmarks[0].title, "https://example.com/");
        restored
            .edit(Some("https://example.com/".into()), None)
            .unwrap();
        assert!(restored.bookmarks.is_empty());
    }
}
