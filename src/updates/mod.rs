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
    pub last: u64,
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
            last: 0,
            retry: 0,
            skipped: None,
            later: 0,
        }
    }
}
impl Preferences {
    pub fn due(&self, at: u64) -> bool {
        self.automatic
            && at >= self.later
            && at >= self.retry
            && at >= self.last.saturating_add(86400)
    }
}
#[derive(Clone, Deserialize, Debug)]
pub struct Asset {
    name: String,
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
    pub setup: Asset,
    sums: Option<Asset>,
}
#[derive(Default, Debug)]
pub struct Catalog {
    pub offers: Vec<Offer>,
    pub diagnostics: Vec<String>,
}
impl Catalog {
    fn add(&mut self, release: &Release, channel: Channel) {
        if release.draft {
            return;
        }
        let tag = &release.tag_name;
        let Ok(version) = Version::parse(tag.strip_prefix('v').unwrap_or(tag)) else {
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
        let Some(setup) = asset(SETUP).filter(|a| official(a) && a.size <= 512 * 1024 * 1024)
        else {
            return;
        };
        let sums = asset(SUMS);
        if sums.is_some_and(|a| !official(a) || a.size > 1024 * 1024)
            || setup
                .digest
                .as_deref()
                .is_some_and(|d| package::expected(Some(d), None).is_err())
            || (sums.is_none() && setup.digest.is_none())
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
            setup: setup.clone(),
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
