use super::{Path, PathBuf, fs, json};
use crate::downloads::paths::local_path;

pub const BROWSERS: [(&str, &str, &str); 6] = [
    ("Chrome", "LOCALAPPDATA", r"Google\Chrome\User Data"),
    ("Edge", "LOCALAPPDATA", r"Microsoft\Edge\User Data"),
    (
        "Brave",
        "LOCALAPPDATA",
        r"BraveSoftware\Brave-Browser\User Data",
    ),
    ("Firefox", "APPDATA", r"Mozilla\Firefox"),
    ("Opera", "APPDATA", r"Opera Software\Opera Stable"),
    ("Opera GX", "APPDATA", r"Opera Software\Opera GX Stable"),
];
#[derive(Clone, serde::Serialize)]
pub struct Profile {
    pub browser: String,
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
}
fn installed(browser: &str) -> bool {
    let binary = match browser {
        "Chrome" => r"Google\Chrome\Application\chrome.exe",
        "Edge" => r"Microsoft\Edge\Application\msedge.exe",
        "Brave" => r"BraveSoftware\Brave-Browser\Application\brave.exe",
        "Firefox" => r"Mozilla Firefox\firefox.exe",
        "Opera" => r"Opera\opera.exe",
        "Opera GX" => r"Opera GX\opera.exe",
        _ => return false,
    };
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .any(|dir| dir.join(binary).is_file() || dir.join("Programs").join(binary).is_file())
}
pub fn scan() -> (Vec<Profile>, Vec<String>) {
    let mut profiles = vec![];
    let mut messages = vec![];
    for (browser, env, folder) in BROWSERS {
        let Some(root) = std::env::var_os(env).map(|p| PathBuf::from(p).join(folder)) else {
            continue;
        };
        if let Err(e) = fs::read_dir(&root) {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                messages.push(format!("{browser} — нет доступа к каталогу"))
            } else if installed(browser) {
                messages.push(format!("{browser} — браузер установлен, профиль не найден"))
            }
            continue;
        }
        let found = discover(&root, browser == "Firefox");
        if found.is_empty() {
            messages.push(format!("{browser} — профиль не найден"))
        }
        profiles.extend(found.into_iter().map(|(name, path)| Profile {
            browser: browser.into(),
            name,
            path,
        }));
    }
    (profiles, messages)
}
pub(super) fn discover(root: &Path, ff: bool) -> Vec<(String, PathBuf)> {
    let mut list = Vec::<(String, PathBuf)>::new();
    let mut add = |name: String, path: PathBuf| {
        if !local_path(&path) || list.iter().any(|(_, p)| p == &path) {
            return;
        }
        let files: &[&str] = if ff {
            &["places.sqlite", "prefs.js", "sessionstore.js"]
        } else {
            &["Bookmarks", "History", "Preferences"]
        };
        if files.iter().any(|f| path.join(f).is_file()) {
            list.push((name, path));
        }
    };
    if ff {
        let ini = fs::read_to_string(root.join("profiles.ini")).unwrap_or_default();
        let installs = fs::read_to_string(root.join("installs.ini")).unwrap_or_default();
        // Install sections can precede named profiles. Prefer the user-visible name.
        for (contents, named) in [(&ini, true), (&ini, false), (&installs, false)] {
            for block in contents.split('[').skip(1) {
                let profile = block.starts_with("Profile");
                if profile != named {
                    continue;
                }
                let field = |key: &str| {
                    block
                        .lines()
                        .find_map(|s| s.trim().strip_prefix(key))
                        .map(str::trim)
                };
                let Some(raw) = field(if profile { "Path=" } else { "Default=" }) else {
                    continue;
                };
                let path = root.join(raw.replace('/', "\\"));
                let name = field("Name=")
                    .map(str::to_owned)
                    .unwrap_or_else(|| basename(&path));
                add(name, path)
            }
        }
        for dir in children(&root.join("Profiles")) {
            add(basename(&dir), dir)
        }
    } else {
        let state = json(&root.join("Local State")).unwrap_or_default();
        add(basename(root), root.to_owned());
        for dir in children(root) {
            let key = basename(&dir);
            if matches!(key.as_str(), "Guest Profile" | "System Profile") {
                continue;
            }
            let meta = &state["profile"]["info_cache"][&key];
            if meta.is_null()
                && !["Preferences", "Bookmarks", "History"]
                    .iter()
                    .any(|f| dir.join(f).is_file())
            {
                continue;
            }
            let name = meta["name"].as_str().map(str::to_owned).or_else(|| {
                json(&dir.join("Preferences"))
                    .ok()
                    .and_then(|v| v["profile"]["name"].as_str().map(str::to_owned))
            });
            let label = name
                .filter(|n| !n.trim().is_empty() && n != &key)
                .map(|name| format!("{name} ({key})"))
                .unwrap_or(key);
            add(label, dir);
        }
    }
    list.sort_by_key(|(_, p)| (p.file_name() != Some("Default".as_ref()), p.clone()));
    list
}
fn basename(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn children(root: &Path) -> Vec<PathBuf> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}
