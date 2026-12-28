pub mod api;
pub mod package;
mod trust;
use semver::Version;
use serde::{Deserialize, Serialize};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SETUP: &str = "Veyra_Setup.exe";
const SUMS: &str = "SHA256SUMS.txt";
const BASE: &str = "https://github.com/Lorkkken/Veyra-Browser/releases/download";
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum Channel {
    Stable,
    Beta,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub channel: Channel,
    pub automatic: bool,
    pub notify: bool,
    pub notice: Option<String>,
    pub retry_network: u64,
    pub last: u64,
    pub successful: u64,
    pub latest: Option<String>,
    pub retry: u64,
    pub skipped: Option<String>,
    pub later: u64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            channel: if VERSION.contains('-') {
                Channel::Beta
            } else {
                Channel::Stable
            },
            automatic: true,
            notify: true,
            notice: None,
            retry_network: 0,
            last: 0,
            successful: 0,
            latest: None,
            retry: 0,
            skipped: None,
            later: 0,
        }
    }
}
impl Preferences {
    pub fn next_check(&self) -> u64 {
        let daily = if self.successful == 0 {
            0
        } else {
            self.successful.saturating_add(86400)
        };
        daily
            .max(self.retry_network)
            .max(self.retry)
            .max(self.later)
    }
    pub fn due(&self, at: u64) -> bool {
        self.automatic && at >= self.next_check()
    }
    pub fn badge(&self, current: &Version) -> bool {
        self.notify
            && self
                .notice
                .as_ref()
                .or(self.latest.as_ref())
                .and_then(|s| normalize(s).ok())
                .is_some_and(|v| {
                    v.cmp_precedence(current).is_gt()
                        && (self.channel == Channel::Beta || v.pre.is_empty())
                })
    }
    pub fn success(&mut self, latest: Option<String>, at: u64) {
        self.successful = at;
        self.retry_network = 0;
        self.retry = 0;
        // Profiles from the previous build only persisted the latest version.
        let prior = self.notice.take().or_else(|| self.latest.take());
        self.notice = match (prior, latest.as_ref()) {
            (Some(old), Some(new)) if normalize(&old).ok() > normalize(new).ok() => Some(old),
            (_, Some(version)) => Some(version.clone()),
            (old, None) => old,
        };
        self.latest = latest;
    }
}
#[derive(Clone, Deserialize, Debug)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    browser_download_url: String,
    digest: Option<String>,
}
#[derive(Deserialize, Debug)]
pub struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}
#[derive(Clone, Debug)]
pub struct Offer {
    pub version: Version,
    pub notes: String,
    pub binary: Asset,
    installer: bool,
    sums: Option<Asset>,
}
#[derive(Default, Debug)]
pub struct Catalog {
    pub offers: Vec<Offer>,
    pub diagnostics: Vec<String>,
}
fn normalize(tag: &str) -> Result<Version, semver::Error> {
    let mut version = Version::parse(
        tag.strip_prefix("v.")
            .or_else(|| tag.strip_prefix('v'))
            .unwrap_or(tag),
    )?;
    if version.pre.as_str() == "stable" {
        version.pre = semver::Prerelease::EMPTY;
    }
    Ok(version)
}
impl Offer {
    pub fn installer(&self) -> bool {
        self.installer
    }
}
impl Catalog {
    pub fn latest(&self) -> Option<&Version> {
        self.offers
            .iter()
            .map(|o| &o.version)
            .max_by(|a, b| a.cmp_precedence(b))
    }
    fn add(&mut self, release: &Release, channel: Channel) {
        if release.draft {
            return;
        }
        let tag = &release.tag_name;
        let Ok(version) = normalize(tag) else {
            if self.diagnostics.len() < 10 {
                self.diagnostics.push(format!(
                    "Пропущен тег без версии SemVer: {}",
                    tag.chars().take(80).collect::<String>()
                ));
            }
            return;
        };
        if channel == Channel::Stable && (release.prerelease || !version.pre.is_empty()) {
            return;
        }
        let asset = |name: &str| release.assets.iter().find(|a| a.name == name);
        let official =
            |a: &Asset| a.size > 0 && a.browser_download_url == format!("{BASE}/{tag}/{}", a.name);
        let portable = format!("Veyra-{tag}.exe");
        let setup = format!("Veyra-{tag}-Setup.exe");
        let Some(binary) = asset(&setup)
            .or_else(|| asset(SETUP))
            .or_else(|| asset(&portable))
            .filter(|a| official(a) && a.size <= 512 * 1024 * 1024)
        else {
            return;
        };
        let sums = asset(SUMS);
        if sums.is_some_and(|a| !official(a) || a.size > 1024 * 1024)
            || binary
                .digest
                .as_deref()
                .is_some_and(|d| package::expected(Some(d), None).is_err())
            || (sums.is_none() && binary.digest.is_none())
        {
            self.diagnostics.push(format!(
                "Версия {version} пропущена: нет пригодной контрольной суммы."
            ));
            return;
        }
        self.offers.push(Offer {
            version,
            notes: release
                .body
                .as_deref()
                .unwrap_or_default()
                .chars()
                .take(12000)
                .collect(),
            binary: binary.clone(),
            installer: binary.name == SETUP || binary.name == setup,
            sums: sums.cloned(),
        });
    }
    pub fn best(&self, current: &Version, skip: Option<&str>) -> Option<&Offer> {
        self.offers
            .iter()
            .filter(|o| {
                o.version.cmp_precedence(current).is_gt()
                    && !skip.is_some_and(|s| s == o.version.to_string())
            })
            .max_by(|a, b| a.version.cmp_precedence(&b.version))
    }
}
pub fn installed() -> Result<Version, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let actual = trust::product_version(&exe)?;
    if actual != VERSION {
        return Err(format!("Версия EXE {actual} отличается от {VERSION}"));
    }
    Version::parse(VERSION).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests;
