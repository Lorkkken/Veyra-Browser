use super::{Catalog, Channel, Release, VERSION, now};
use reqwest::{
    blocking::{Client, Response},
    header::HeaderMap,
    redirect::Policy,
};
use std::{io::Read, time::Duration};
const API: &str = "https://api.github.com/repos/Lorkkken/Veyra-Browser/releases?per_page=100";
pub fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(format!("Veyra-Browser/{VERSION}"))
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .redirect(Policy::custom(|attempt| {
            let u = attempt.url();
            if attempt.previous().len() < 4
                && u.scheme() == "https"
                && u.port().is_none()
                && matches!(
                    u.host_str(),
                    Some(
                        "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                            | "github-releases.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|e| e.without_url().to_string())
}
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    pub retry: u64,
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { message, retry: 0 }
    }
}
#[derive(Default)]
pub struct Cache(Vec<Page>);
struct Page {
    etag: Option<String>,
    releases: Vec<Release>,
    more: bool,
}
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}
pub fn read(response: Response, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Ошибка чтения ответа")?;
    if bytes.len() as u64 > limit {
        return Err("Слишком большой ответ".into());
    }
    Ok(bytes)
}
pub fn check(cache: &mut Cache, channel: Channel) -> Result<Catalog, Failure> {
    let http = client()?;
    scan(cache, channel, |page, tag| {
        let mut req = http
            .get(format!("{API}&page={page}"))
            .header("Accept", "application/vnd.github+json");
        if let Some(tag) = tag {
            req = req.header("If-None-Match", tag)
        }
        let response = req
            .send()
            .map_err(|e| format!("GitHub недоступен: {}", e.without_url()))?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = if status == 200 {
            read(response, 8 * 1024 * 1024)?
        } else {
            vec![]
        };
        Ok(Reply {
            status,
            headers,
            body,
        })
    })
}
pub fn scan(
    cache: &mut Cache,
    channel: Channel,
    mut get: impl FnMut(usize, Option<&str>) -> Result<Reply, String>,
) -> Result<Catalog, Failure> {
    let mut catalog = Catalog::default();
    for i in 0..50 {
        let old = cache.0.get(i);
        let Reply {
            status,
            headers,
            body,
        } = get(i + 1, old.and_then(|p| p.etag.as_deref()))
            .map_err(|_| String::from("Не удалось подключиться к GitHub."))?;
        let header = |key: &str| headers.get(key).and_then(|h| h.to_str().ok());
        match status {
            304 if old.is_some() => {}
            200 => {
                let mut releases: Vec<Release> = serde_json::from_slice(&body)
                    .map_err(|_| String::from("Не удалось обработать данные релизов."))?;
                for r in &mut releases {
                    if let Some(notes) = &mut r.body {
                        notes.truncate(notes.floor_char_boundary(12000))
                    }
                    let portable = format!("Veyra-{}.exe", r.tag_name);
                    let setup = format!("Veyra-{}-Setup.exe", r.tag_name);
                    r.assets.retain(|a| {
                        matches!(a.name.as_str(), super::SETUP | super::SUMS)
                            || a.name == setup
                            || a.name == portable
                    });
                }
                let more =
                    header("link").map_or(releases.len() == 100, |s| s.contains("rel=\"next\""));
                let page = Page {
                    releases,
                    etag: header("etag").map(str::to_owned),
                    more,
                };
                if i == cache.0.len() {
                    cache.0.push(page)
                } else {
                    cache.0[i] = page
                }
            }
            403 | 429 => {
                let delay = header("retry-after")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(60);
                let reset = header("x-ratelimit-reset")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                return Err(Failure {
                    message: format!(
                        "Превышен лимит запросов GitHub API (HTTP {status}). Повторите позже."
                    ),
                    retry: reset.max(now().saturating_add(delay)),
                });
            }
            _ => return Err(format!("Не удалось подключиться к GitHub. HTTP {status}").into()),
        }
        let page = &cache.0[i];
        for r in &page.releases {
            catalog.add(r, channel)
        }
        if !page.more {
            cache.0.truncate(i + 1);
            return Ok(catalog);
        }
    }
    Err(String::from("Слишком много страниц релизов").into())
}
