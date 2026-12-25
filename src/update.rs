//! Local version information. No update service is configured.
#[cfg(target_os = "windows")]
use std::path::PathBuf;
use crate::events::UserEvent;
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::{
    path::Path,
    time::{Duration, Instant},
};
use std::{
    process::{Command, Stdio},
    sync::LazyLock,
    thread,
};
use tao::event_loop::EventLoopProxy;
const BETA_BUILD: Option<&str> = option_env!("VEYRA_BETA_BUILD");
// Не задан по умолчанию. При сборке можно указать HTTPS-адрес своего JSON-манифеста.
const UPDATE_FEED: Option<&str> = option_env!("VEYRA_UPDATE_FEED");
pub const UPDATED_FLAG: &str = "--updated";
/// Версия: выпуск `1.2.3` или бета-версия `1.2.3-beta.N` после него.
/// Порядок полей задаёт сравнение: `1.2.3` < `1.2.3-beta.5` < `1.2.3-beta.9` < `1.2.4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32, Option<u32>);

/// Число без знака и ведущего `+`, не длиннее 9 цифр.
fn number(p: &str) -> Option<u32> {
    (!p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
        .then(|| p.parse().ok())
        .flatten()
}

impl Version {
    /// `v1.2.3`, `1.2.3` или `1.2.3-beta.N` (N ≥ 1). Другие предварительные
    /// версии (`1.2.3-rc1`) не принимаем.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        let (main, beta) = match s.split_once("-beta.") {
            Some((main, beta)) => (main, Some(number(beta).filter(|&n| n > 0)?)),
            None => (s, None),
        };
        let mut parts = main.split('.').map(number);
        let version = Self(parts.next()??, parts.next()??, parts.next()??, beta);
        parts.next().is_none().then_some(version)
    }

    pub fn current() -> Self {
        let Self(major, minor, patch, _) =
            Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0, None));
        let beta = BETA_BUILD.and_then(number).filter(|&n| n > 0);
        Self(major, minor, patch, beta)
    }

    /// Бета-версия, а не выпуск.
    pub fn is_beta(&self) -> bool {
        self.3.is_some()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        match self.3 {
            Some(n) => write!(f, "-beta.{n}"),
            None => Ok(()),
        }
    }
}

pub fn current_string() -> &'static str {
    static TEXT: LazyLock<String> = LazyLock::new(|| Version::current().to_string());
    &TEXT
}
#[derive(Debug)]
pub struct Release {
    version: Version,
    page: String,
}

fn https_url(value: &str) -> Option<url::Url> {
    let url = url::Url::parse(value).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

fn feed() -> Option<url::Url> {
    https_url(UPDATE_FEED?)
}

fn read_release(feed: &url::Url) -> Result<Release, String> {
    let output = curl()
        .args([
            "--fail",
            "--location",
            "--max-redirs",
            "3",
            "--max-time",
            "20",
            "--max-filesize",
            "4096",
        ])
        .arg(feed.as_str())
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() || output.stdout.len() > 4096 {
        return Err("Не удалось прочитать манифест обновлений".into());
    }
    #[derive(Deserialize)]
    struct Manifest {
        version: String,
        page: String,
    }
    let manifest: Manifest = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let version = Version::parse(&manifest.version).ok_or("Некорректная версия")?;
    let page = https_url(&manifest.page).ok_or("Некорректная страница выпуска")?;
    if page.origin() != feed.origin() {
        return Err("Страница выпуска должна находиться на сервере манифеста".into());
    }
    Ok(Release {
        version,
        page: page.into(),
    })
}
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NotesWhich {
    Next,
    Current,
}
#[derive(Debug, Clone, Copy)]
pub struct NotesRange {
    pub from: Option<Version>,
    pub to: Version,
}
#[derive(Debug, Clone, Serialize)]
pub struct NotesSection {
    pub title: String,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Checked {
    #[default]
    Never,
    Ok,
    Failed,
}
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Manual,
}
#[derive(Debug)]
pub enum UpdateEvent {
    Checked(Result<Release, String>, bool),
    Notes(NotesWhich, NotesRange, Result<Vec<NotesSection>, String>),
}
#[derive(Debug, Serialize)]
pub struct View {
    pub configured: bool,
    pub current: String,
    pub latest: Option<String>,
    pub phase: Phase,
    pub received: u64,
    pub error: String,
    pub checked: Checked,
    pub check_error: String,
    pub how: How,
    pub command: String,
    pub page: String,
    pub manual: bool,
    pub busy: bool,
    pub beta: bool,
    pub beta_build: bool,
    pub beta_available: bool,
    pub updated_from: Option<String>,
}
pub struct Updater {
    updated_from: Option<Version>,
    checked: Checked,
    error: String,
    latest: Option<Release>,
}
impl Updater {
    pub fn new() -> Self {
        Self {
            updated_from: None,
            checked: Checked::Never,
            error: String::new(),
            latest: None,
        }
    }
    pub fn set_updated_from(&mut self, from: Option<Version>) {
        self.updated_from = from;
    }
    pub fn set_beta(&mut self, _beta: bool) -> bool {
        false
    }
    // Future sources can be connected here after a product-owned endpoint is configured.
    // No background checks run without a source.
    pub fn tick(&mut self, _enabled: bool, _events: &EventLoopProxy<UserEvent>) {}
    pub fn check(&mut self, events: &EventLoopProxy<UserEvent>, manual: bool) -> bool {
        if !manual {
            return false;
        }
        let Some(feed) = feed() else { return false };
        let events = events.clone();
        thread::spawn(move || {
            let _ = events.send_event(UserEvent::Update(UpdateEvent::Checked(
                read_release(&feed),
                true,
            )));
        });
        true
    }
    pub fn install(&mut self, _events: &EventLoopProxy<UserEvent>) -> bool {
        false
    }
    pub fn notes(&self, which: NotesWhich, events: &EventLoopProxy<UserEvent>) {
        let range = NotesRange {
            from: if matches!(which, NotesWhich::Next) {
                Some(Version::current())
            } else {
                self.updated_from
            },
            to: if matches!(which, NotesWhich::Next) {
                self.latest
                    .as_ref()
                    .map(|r| r.version)
                    .unwrap_or_else(Version::current)
            } else {
                Version::current()
            },
        };
        let sections = if matches!(which, NotesWhich::Current) {
            vec![NotesSection {
                title: format!("Veyra Browser {}", range.to),
                text: "Обновлены интерфейс и оформление. Диагностика хранится локально. Автоматические обновления отключены.".into(),
            }]
        } else {
            Vec::new()
        };
        let _ = events.send_event(UserEvent::Update(UpdateEvent::Notes(
            which,
            range,
            Ok(sections),
        )));
    }
    pub fn on_checked(&mut self, result: Result<Release, String>, _manual: bool) -> bool {
        self.checked = if result.is_ok() {
            Checked::Ok
        } else {
            Checked::Failed
        };
        match result {
            Ok(release) => {
                self.latest = (release.version > Version::current()).then_some(release);
                self.error.clear();
            }
            Err(error) => {
                self.latest = None;
                self.error = error;
            }
        }
        true
    }
    pub fn view(&self, manual: bool, busy: bool) -> View {
        View {
            configured: feed().is_some(),
            current: current_string().into(),
            latest: self.latest.as_ref().map(|r| r.version.to_string()),
            phase: Phase::Idle,
            received: 0,
            error: String::new(),
            checked: self.checked,
            check_error: self.error.clone(),
            how: How::Manual,
            command: String::new(),
            page: self
                .latest
                .as_ref()
                .map(|r| r.page.clone())
                .unwrap_or_default(),
            manual,
            busy,
            beta: false,
            beta_build: Version::current().is_beta(),
            beta_available: false,
            updated_from: self.updated_from.map(|v| v.to_string()),
        }
    }
}
pub fn finish() {}
pub fn cleanup() {}

#[cfg(windows)]
fn curl_exe() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join(r"System32\curl.exe"))
        .unwrap_or_else(|| PathBuf::from("curl.exe"))
}

pub(crate) fn curl() -> Command {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(curl_exe());
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: без мигающей консоли
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("curl");
    // `-q` первым: не читать пользовательский .curlrc.
    cmd.args(["-q", "--silent", "--show-error", "--connect-timeout", "15"])
        .arg("--user-agent")
        .arg(format!("Veyra Browser/{}", Version::current()))
        .stdin(Stdio::null());
    cmd.args(["--proto", "=https", "--proto-redir", "=https"]);
    cmd
}

/// WebView2 прежнего процесса — закрытого, обновлённого или вылетевшего — уходит
/// чуть позже него самого. Если создать окружение раньше, новые webview прицепятся
/// к уходящему процессу браузера, а то и не создадутся вовсе («Требуемый ресурс
/// занят»). Вызывается главным экземпляром, когда профиль уже его: живого Veyra Browser
/// с этими папками нет, и в обычный запуск ждать нечего.
#[cfg(windows)]
pub fn wait_webview(paths: &crate::storage::Paths) {
    let locks = webview_locks(&paths.root);
    let busy = || {
        locks
            .iter()
            .any(|l| l.exists() && std::fs::remove_file(l).is_err())
    };
    let free_within = |time: Duration| {
        let deadline = Instant::now() + time;
        while busy() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
        }
        !busy()
    };
    // Движок закрытого Veyra Browser обычно уходит за секунду-две.
    if free_within(Duration::from_secs(5)) {
        return;
    }
    // Не ушёл — он ничей (профиль наш, см. `instance`): с другими аргументами движка
    // окно к нему не подключится (0x8007139F, #67), а сам он, бывало, жил минутами.
    crate::system::leftover::kill(&paths.root);
    free_within(Duration::from_secs(5));
}

#[cfg(not(windows))]
pub fn wait_webview(_paths: &crate::storage::Paths) {}

/// `lockfile` Chromium в папках данных WebView2: вкладки, интерфейс и панели ИИ.
#[cfg(windows)]
fn webview_locks(root: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![root.join("webview")];
    if let Ok(entries) = std::fs::read_dir(root) {
        dirs.extend(
            entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("ai-"))
                .map(|e| e.path()),
        );
    }
    dirs.into_iter()
        .map(|d| d.join("EBWebView").join("lockfile"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_validated() {
        assert_eq!(Version::parse("v1.2.3"), Some(Version(1, 2, 3, None)));
        assert_eq!(
            Version::parse("1.2.3-beta.4"),
            Some(Version(1, 2, 3, Some(4)))
        );
        for invalid in ["", "1.2", "1.2.3.4", "1.2.3-beta.0", "1.2.+3"] {
            assert!(Version::parse(invalid).is_none());
        }
    }

    #[test]
    fn update_urls_require_https_without_credentials() {
        let secure = format!("{}://example.org/manifest", "https");
        let insecure = format!("{}://example.org/manifest", "http");
        let credentials = format!("{}://user@example.org/manifest", "https");
        assert!(https_url(&secure).is_some());
        assert!(https_url(&insecure).is_none());
        assert!(https_url(&credentials).is_none());
    }
}
