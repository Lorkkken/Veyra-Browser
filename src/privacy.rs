use crate::{settings, window};
use windows::{Win32::Foundation::HWND, core::Result};
#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct Clear {
    pub cache: bool,
    pub site: bool,
    pub cookies: bool,
    pub history: bool,
    pub downloads: bool,
    pub search: bool,
    pub permissions: bool,
    pub hours: u64,
}
impl Clear {
    pub fn description(&self) -> Option<String> {
        if (self.permissions && self.hours != 0) || !matches!(self.hours, 0 | 1 | 24 | 168 | 672) {
            return None;
        }
        let names = [
            (self.cache, "Кеш"),
            (self.site, "Данные сайтов"),
            (self.cookies, "Cookies"),
            (self.history, "История посещений"),
            (self.search, "Поиск Veyra"),
            (self.downloads, "Записи загрузок"),
            (self.permissions, "Разрешения сайтов"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect::<Vec<_>>();
        let period = if self.hours == 0 {
            "всё время".into()
        } else {
            format!("последние {} ч", self.hours)
        };
        (!names.is_empty()).then(|| format!("Удалить за {period}?\n{}", names.join("\n")))
    }
    pub fn local(&self, hwnd: HWND, since: u64) -> Result<()> {
        if self.history || self.search {
            settings::change(|p| {
                p.history.clear(since, self.search, self.history);
                if self.history {
                    std::sync::Arc::make_mut(&mut p.visits)
                        .retain(|(_, t)| *t >= 0 && (*t as u64) < since);
                }
                Ok(())
            })?;
            settings::flush()?;
        }
        if self.downloads {
            window::download_ui::clear_since(hwnd, since)?;
        }
        Ok(())
    }
}

#[test]
fn respects_ranges() {
    let tmp = tempfile::tempdir().unwrap();
    settings::load(tmp.path().join("prefs.json")).unwrap();
    settings::change(|p| {
        p.visits = std::sync::Arc::new(vec![("a".into(), 10), ("b".into(), 20)]);
        Ok(())
    })
    .unwrap();
    let c = Clear {
        history: true,
        hours: 1,
        ..Default::default()
    };
    c.local(HWND::default(), 20).unwrap();
    assert_eq!(settings::read(|p| p.visits.len()), 1);
    assert!(
        Clear {
            permissions: true,
            ..c
        }
        .description()
        .is_none()
    );
}
