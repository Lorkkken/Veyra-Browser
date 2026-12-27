use crate::navigation;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    title: String,
    url: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    clock: bool,
    size: u8,
    color: String,
    twelve: bool,
    date: bool,
    format: String,
    search: bool,
    links: Vec<Link>,
    background: String,
    pub image: bool,
    dim: u8,
}
impl Default for Home {
    fn default() -> Self {
        Self {
            clock: true,
            size: 40,
            color: String::new(),
            twelve: false,
            date: true,
            format: "long".into(),
            search: true,
            links: [
                ("Google", "www.google.com"),
                ("Wikipedia", "www.wikipedia.org"),
                ("YouTube", "www.youtube.com"),
                ("GitHub", "github.com"),
            ]
            .into_iter()
            .map(|(title, host)| Link {
                title: title.into(),
                url: format!("https://{host}/"),
            })
            .collect(),
            background: String::new(),
            image: false,
            dim: 30,
        }
    }
}
impl Home {
    pub fn valid(&self) -> bool {
        let color = |s: &str| {
            s.is_empty()
                || (s.len() == 7
                    && s.starts_with('#')
                    && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        };
        color(&self.color)
            && color(&self.background)
            && self.dim <= 80
            && (24..=96).contains(&self.size)
            && matches!(self.format.as_str(), "long" | "short" | "iso")
            && self.links.len() <= 24
            && self.links.iter().all(|l| {
                !l.title.trim().is_empty()
                    && l.title.len() <= 256
                    && l.url.len() <= 2048
                    && navigation::is_web_url(&l.url)
            })
    }
}
pub fn valid_image(data: &str) -> bool {
    data.len() <= 4_000_000
        && data
            .strip_prefix("data:image/webp;base64,UklGR")
            .is_some_and(|s| {
                s.len() > 16
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
            })
}
pub fn payload() -> serde_json::Value {
    crate::settings::read(
        |p| serde_json::json!({"home":p.home,"suggestions":p.suggestions,"image":if p.home.image {p.image.as_str()}else{""}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_validation() {
        let _apt = crate::app::Apartment::init().unwrap();
        let mut h = Home::default();
        assert!(h.valid());
        h.dim = 81;
        assert!(!h.valid());
        h.dim = 80;
        h.links[0].url = "javascript:alert(1)".into();
        assert!(!h.valid());
    }
}
