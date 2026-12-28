use crate::{
    navigation,
    settings::{Bookmark, Preferences, Search},
};
use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
pub type Cancel = Arc<AtomicBool>;
type Res<T> = Result<T, String>;
#[derive(serde::Deserialize, Default, Clone, Copy)]
pub struct Options {
    pub marks: bool,
    pub visits: bool,
    pub search: bool,
    pub bar: bool,
    pub tabs: bool,
}
#[derive(Default)]
pub struct BrowserImportManager {
    marks: Vec<Bookmark>,
    visits: Vec<(String, i64)>,
    search: Option<Search>,
    bar: Option<bool>,
    pub tabs: Vec<String>,
    notes: Vec<String>,
}
fn json(path: &Path) -> Res<Value> {
    let file = fs::File::open(path).map_err(file_error)?;
    if file.metadata().map_err(file_error)?.len() > 64 * 1024 * 1024 {
        return Err("JSON больше 64 МБ".into());
    }
    let mut reader = std::io::BufReader::new(file);
    use std::io::BufRead;
    if reader
        .fill_buf()
        .map_err(file_error)?
        .starts_with(&[0xef, 0xbb, 0xbf])
    {
        reader.consume(3);
    }
    serde_json::from_reader(reader).map_err(|_| "Формат JSON не поддерживается".into())
}
mod profiles;
#[cfg(test)]
use profiles::discover;
pub use profiles::{Profile, scan};
mod preview;
fn check(cancel: &Cancel) -> Res<()> {
    if cancel.load(Ordering::Relaxed) {
        Err("Импорт отменён".into())
    } else {
        Ok(())
    }
}
const LOCKED: &str = "База заблокирована. Закройте исходный браузер и повторите импорт.";
fn file_error(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "Нет доступа к файлу",
        std::io::ErrorKind::NotFound => "Файл не найден",
        _ if matches!(e.raw_os_error(), Some(32 | 33)) => LOCKED,
        _ => "Ошибка чтения файла",
    }
    .into()
}
fn sql_error(error: rusqlite::Error) -> String {
    use rusqlite::ErrorCode::*;
    match error.sqlite_error_code() {
        Some(DatabaseBusy | DatabaseLocked | FileLockingProtocolFailed) => LOCKED,
        Some(PermissionDenied | CannotOpen | ReadOnly) => {
            "Нет доступа к базе. Закройте исходный браузер и повторите импорт."
        }
        Some(NotADatabase | DatabaseCorrupt | Unknown) => {
            "Формат базы не поддерживается или файл повреждён"
        }
        _ => "Ошибка чтения базы",
    }
    .into()
}
fn snapshot(path: &Path, cancel: &Cancel) -> Res<Connection> {
    use std::os::windows::fs::OpenOptionsExt;
    check(cancel)?;
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let mut journal = path.as_os_str().to_owned();
    journal.push("-journal");
    let mut shm = path.as_os_str().to_owned();
    shm.push("-shm");
    // Prevent new writers while opening a quiescent WAL database without creating sidecars.
    let guard = fs::OpenOptions::new().read(true).share_mode(1).open(path);
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    let source = if guard.is_ok()
        && !Path::new(&wal).try_exists().map_err(file_error)?
        && !Path::new(&journal).try_exists().map_err(file_error)?
    {
        let mut uri =
            reqwest::Url::from_file_path(path).map_err(|_| "Некорректный путь профиля")?;
        uri.set_query(Some("immutable=1"));
        Connection::open_with_flags(uri.as_str(), flags | OpenFlags::SQLITE_OPEN_URI)
    } else {
        fs::File::open(path).map_err(file_error)?;
        if Path::new(&wal).exists() && !Path::new(&shm).exists() {
            return Err(LOCKED.into());
        }
        Connection::open_with_flags(path, flags)
    }
    .map_err(sql_error)?;
    source
        .busy_timeout(std::time::Duration::from_millis(250))
        .map_err(sql_error)?;
    source.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; BEGIN; SELECT count(*) FROM sqlite_schema;").map_err(sql_error)?;
    // SQLite owns and removes the private temporary database. Large histories can spill
    // out of the page cache without retaining the entire source database in memory.
    let mut db = Connection::open("").map_err(sql_error)?;
    {
        let backup = Backup::new(&source, &mut db).map_err(sql_error)?;
        loop {
            check(cancel)?;
            match backup.step(256).map_err(sql_error)? {
                StepResult::Done => break,
                StepResult::More => {}
                _ => return Err(LOCKED.into()),
            }
        }
    }
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .map_err(sql_error)?;
    let stop = cancel.clone();
    db.progress_handler(2000, Some(move || stop.load(Ordering::Relaxed)));
    Ok(db)
}
fn safe(url: &str) -> bool {
    url.len() <= 16384
        && navigation::is_web_url(url)
        && !url.to_ascii_lowercase().contains(".veyra.invalid")
}
impl BrowserImportManager {
    fn mark(&mut self, url: &str, title: &str, group: &str) {
        if safe(url)
            && group.len() <= 256
            && !group.chars().any(char::is_control)
            && self.marks.len() < 20000
        {
            self.marks.push(Bookmark {
                url: url.into(),
                title: if title.is_empty() { url } else { title }
                    .chars()
                    .take(500)
                    .collect(),
                group: group.into(),
                icon: vec![],
            })
        }
    }
    fn tree(&mut self, node: &Value, parent: &str, cancel: &Cancel) -> Res<()> {
        check(cancel)?;
        let title = node["name"].as_str().unwrap_or("").trim();
        if let Some(url) = node["url"].as_str() {
            self.mark(url, title, parent)
        } else if let Some(children) = node["children"].as_array() {
            let folder = format!("{parent} / {title}")
                .trim_matches([' ', '/'])
                .to_string();
            for child in children {
                self.tree(child, &folder, cancel)?
            }
        }
        Ok(())
    }
    fn rows(&mut self, db: &Connection, sql: &str, marks: bool, cancel: &Cancel) -> Res<()> {
        let mut q = db.prepare(sql).map_err(sql_error)?;
        let mut rows = q.query([]).map_err(sql_error)?;
        while let Some(row) = rows.next().map_err(sql_error)? {
            check(cancel)?;
            let Some(url) = row.get::<_, Option<String>>(0).map_err(sql_error)? else {
                continue;
            };
            if marks {
                self.mark(
                    &url,
                    &row.get::<_, String>(1).unwrap_or_default(),
                    &row.get::<_, String>(2).unwrap_or_default(),
                )
            } else if safe(&url) {
                let Some(time) = row.get::<_, Option<i64>>(1).map_err(sql_error)? else {
                    continue;
                };
                if time > 0 {
                    self.visits.push((url, time))
                }
            }
        }
        Ok(())
    }
    pub fn read(
        path: &Path,
        ff: bool,
        o: Options,
        cancel: &Cancel,
        mut progress: impl FnMut(&str),
    ) -> Res<Self> {
        let _apt = crate::app::Apartment::init().map_err(|e| e.to_string())?;
        let mut out = Self::default();
        let mut places = None;
        if ff && (o.marks || o.visits) {
            progress("Снимок places.sqlite");
            places = Some(snapshot(&path.join("places.sqlite"), cancel)?)
        }
        if o.marks {
            progress("Закладки");
            if let Some(db) = &places {
                out.rows(db,"WITH RECURSIVE folders(id,path,depth) AS (SELECT id,'',0 FROM moz_bookmarks WHERE parent=0 AND type=2 UNION ALL SELECT b.id,trim(f.path||' / '||coalesce(b.title,''),' /'),depth+1 FROM moz_bookmarks b JOIN folders f ON b.parent=f.id WHERE b.type=2 AND depth<64) SELECT p.url,b.title,f.path FROM moz_bookmarks b JOIN folders f ON f.id=b.parent JOIN moz_places p ON b.fk=p.id WHERE b.type=1 ORDER BY b.parent,b.position LIMIT 20000",true,cancel)?
            } else {
                let data = json(&path.join("Bookmarks"))?;
                for node in data["roots"]
                    .as_object()
                    .ok_or("Неизвестный формат закладок")?
                    .values()
                {
                    out.tree(node, "", cancel)?
                }
            }
        }
        if o.visits {
            progress("История посещений");
            if let Some(db) = &places {
                out.rows(db,"SELECT p.url,v.visit_date/1000000 FROM moz_historyvisits v JOIN moz_places p ON p.id=v.place_id ORDER BY v.visit_date DESC LIMIT 50000",false,cancel)?
            } else {
                let db = snapshot(&path.join("History"), cancel)?;
                out.rows(&db,"SELECT u.url,v.visit_time/1000000-11644473600 FROM visits v JOIN urls u ON u.id=v.url ORDER BY v.visit_time DESC LIMIT 50000",false,cancel)?
            }
        }
        if o.search || o.bar {
            progress("Настройки");
            if ff {
                let prefs = fs::read_to_string(path.join("prefs.js")).map_err(file_error)?;
                if o.bar {
                    out.bar = prefs.lines().find_map(|s| {
                        match s
                            .strip_prefix("user_pref(\"browser.toolbars.bookmarks.visibility\", ")?
                        {
                            "\"always\");" => Some(true),
                            "\"never\");" => Some(false),
                            _ => None,
                        }
                    })
                }
            } else {
                let prefs = json(&path.join("Preferences"))?;
                if o.bar {
                    out.bar = prefs["bookmark_bar"]["show_on_all_tabs"].as_bool()
                }
                if o.search {
                    let provider = &prefs["default_search_provider_data"]["template_url_data"];
                    let url = provider["url"]
                        .as_str()
                        .or_else(|| prefs["default_search_provider"]["search_url"].as_str())
                        .unwrap_or("");
                    out.search = match reqwest::Url::parse(url)
                        .ok()
                        .as_ref()
                        .and_then(|u| u.host_str())
                    {
                        Some("www.google.com" | "google.com" | "www.google.ru") => {
                            Some(Search::Google)
                        }
                        Some("www.bing.com" | "bing.com") => Some(Search::Bing),
                        Some("duckduckgo.com" | "www.duckduckgo.com") => Some(Search::DuckDuckGo),
                        Some("search.brave.com") => Some(Search::Brave),
                        Some("yandex.ru" | "ya.ru" | "yandex.com") => Some(Search::Yandex),
                        _ if url.starts_with("{google:baseURL}") => Some(Search::Google),
                        _ => None,
                    }
                }
            }
            if o.bar && out.bar.is_none() {
                out.notes.push("Настройка панели недоступна".into())
            }
            if o.search && out.search.is_none() {
                out.notes.push("Поисковик не распознан".into())
            }
        }
        if o.tabs && ff {
            let data = json(&path.join("sessionstore.js"))?;
            for win in data["windows"]
                .as_array()
                .ok_or("Неизвестный формат сессии")?
            {
                if win["isPrivate"] == true {
                    continue;
                }
                for tab in win["tabs"].as_array().into_iter().flatten() {
                    if let Some(i) = tab["index"].as_u64().and_then(|i| i.checked_sub(1))
                        && let Some(url) = tab["entries"][i as usize]["url"].as_str()
                        && safe(url)
                        && out.tabs.len() < 20
                        && !out.tabs.iter().any(|v| v == url)
                    {
                        out.tabs.push(url.into())
                    }
                }
            }
        }
        check(cancel)?;
        Ok(out)
    }
    pub fn summary(&self) -> String {
        format!(
            "Закладки — {}, посещения — {}, вкладки — {}, поисковик — {}, панель — {}. {}",
            self.marks.len(),
            self.visits.len(),
            self.tabs.len(),
            usize::from(self.search.is_some()),
            usize::from(self.bar.is_some()),
            self.notes.join(". ")
        )
    }
    pub fn merge(&self, p: &mut Preferences) -> usize {
        let mut urls: HashSet<_> = p.bookmarks.iter().map(|b| b.url.clone()).collect();
        let mut groups: HashSet<_> = p.groups.iter().cloned().collect();
        let mut added = 0;
        for b in &self.marks {
            if urls.insert(b.url.clone()) {
                if !b.group.is_empty() && groups.insert(b.group.clone()) {
                    p.groups.push(b.group.clone())
                }
                p.bookmarks.push(b.clone());
                added += 1;
            }
        }
        if !self.visits.is_empty() {
            let visits = Arc::make_mut(&mut p.visits);
            let before = visits.len();
            visits.extend(self.visits.iter().cloned());
            visits.sort_unstable_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
            visits.dedup();
            added += visits.len() - before;
        }
        if let Some(search) = self.search {
            p.search = search
        }
        if let Some(show) = self.bar {
            p.hide_bar = !show
        }
        added
    }
}
#[cfg(test)]
mod tests;
