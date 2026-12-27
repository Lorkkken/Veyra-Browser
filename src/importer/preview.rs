use super::{BrowserImportManager, Cancel, Options, Profile, Res, check, snapshot, sql_error};
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl Profile {
    pub fn preview(&self, cancel: &Cancel) -> Res<Value> {
        let path = &self.path;
        let ff = self.browser == "Firefox";
        let mut categories = BTreeMap::new();
        let mut read = |name: &'static str, o: Options| {
            let result = BrowserImportManager::read(path, ff, o, cancel, |_| {});
            let value = match result {
                Ok(data) => match name {
                    "marks" => json!(data.marks.len()),
                    "tabs" => json!(data.tabs.len()),
                    "bar" => data.bar.map_or_else(
                        || json!("Нет настройки панели"),
                        |show| {
                            json!(if show {
                                "Показать панель"
                            } else {
                                "Скрыть панель"
                            })
                        },
                    ),
                    _ => data
                        .search
                        .map_or_else(|| json!("Не распознана"), |search| json!(search)),
                },
                Err(e) => json!(e),
            };
            categories.insert(name, value);
        };
        if !ff {
            read(
                "marks",
                Options {
                    marks: true,
                    ..Default::default()
                },
            )
        }
        if !ff {
            read(
                "search",
                Options {
                    search: true,
                    ..Default::default()
                },
            )
        }
        read(
            "bar",
            Options {
                bar: true,
                ..Default::default()
            },
        );
        if ff && path.join("sessionstore.js").is_file() {
            read(
                "tabs",
                Options {
                    tabs: true,
                    ..Default::default()
                },
            )
        }
        if ff {
            categories.insert("search", json!("Формат Firefox не поддерживается"));
        }
        categories.entry("tabs").or_insert_with(|| {
            json!(if ff {
                "Нет сессии JSON"
            } else {
                "Бинарная сессия Chromium"
            })
        });
        check(cancel)?;
        let db = snapshot(
            &path.join(if ff { "places.sqlite" } else { "History" }),
            cancel,
        );
        let count = |query: &str| -> Value {
            match db.as_ref().map_err(Clone::clone).and_then(|db| {
                db.query_row(query, [], |r| r.get::<_, usize>(0))
                    .map_err(sql_error)
            }) {
                Ok(n) => json!(n),
                Err(e) => json!(e),
            }
        };
        if ff {
            categories.insert("marks",count("SELECT count(*) FROM (SELECT p.url FROM moz_bookmarks b JOIN moz_places p ON b.fk=p.id WHERE b.type=1 AND (p.url LIKE 'https://%' OR p.url LIKE 'http://%') LIMIT 20000)"));
        }
        categories.insert("visits",count(if ff{
 "SELECT count(*) FROM (SELECT p.url FROM moz_historyvisits v JOIN moz_places p ON p.id=v.place_id WHERE v.visit_date>0 AND (p.url LIKE 'https://%' OR p.url LIKE 'http://%') LIMIT 50000)"
 }else{
 "SELECT count(*) FROM (SELECT u.url FROM visits v JOIN urls u ON u.id=v.url WHERE v.visit_time>11644473600000000 AND (u.url LIKE 'https://%' OR u.url LIKE 'http://%') LIMIT 50000)"
 }));
        check(cancel)?;
        let available = |name: &str| match name {
            "bar" => matches!(
                categories[name].as_str(),
                Some("Показать панель" | "Скрыть панель")
            ),
            "search" => matches!(
                categories[name].as_str(),
                Some("Google" | "Bing" | "DuckDuckGo" | "Yandex" | "Brave")
            ),
            _ => categories[name].as_u64().unwrap_or_default() > 0,
        };
        Ok(
            json!({"categories":categories,"available":categories.keys().filter(|k|available(k)).collect::<Vec<_>>()}),
        )
    }
}
