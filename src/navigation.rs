use std::ffi::OsString;

use windows::{
    Foundation::Uri,
    Win32::Foundation::E_INVALIDARG,
    core::{Error, HSTRING, Result},
};

pub const HOME: &str = crate::new_tab::URL;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum Command {
    Back = 1,
    Forward,
    Reload,
    Stop,
    Home,
}

pub fn startup_url(argument: Option<OsString>) -> Result<String> {
    let Some(argument) = argument else {
        return Ok(HOME.into());
    };
    let path = std::path::Path::new(&argument);
    if crate::downloads::paths::local_path(path)
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
        && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
    {
        return reqwest::Url::from_file_path(path)
            .map(String::from)
            .map_err(|_| E_INVALIDARG.into());
    }
    argument
        .into_string()
        .ok()
        .filter(|url| is_web_url(url))
        .ok_or_else(|| {
            Error::new(
                E_INVALIDARG,
                "Expected an HTTP or HTTPS URL without embedded credentials.",
            )
        })
}

pub fn is_web_url(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || host.is_empty()
        || host.contains('@')
        || url.contains('\\')
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    Uri::CreateUri(&HSTRING::from(url))
        .and_then(|uri| uri.Host())
        .is_ok_and(|host| !host.is_empty())
}

pub fn valid_template(template: &str) -> bool {
    let Some(rest) = template.strip_prefix("https://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    template.len() <= 2048
        && !host.contains('%')
        && !host.to_ascii_lowercase().contains(".veyra.invalid")
        && !template.contains('#')
        && path.matches("%s").count() == 1
        && is_web_url(&template.replace("%s", "test"))
}
pub fn resolve(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_control) {
        return None;
    }
    if input.contains("://") {
        return is_web_url(input).then(|| input.to_owned());
    }
    let host = input.split(['/', '?', '#']).next()?;
    if !input.contains(char::is_whitespace)
        && (host.contains('.')
            || host.starts_with('[')
            || host.split(':').next() == Some("localhost"))
    {
        let url = format!("https://{input}");
        return is_web_url(&url).then_some(url);
    }
    if host.contains(':') || input.contains('\\') {
        return None;
    }
    use std::fmt::Write;
    let template = crate::settings::read(|p| p.search.template(&p.custom).to_owned());
    let (prefix, suffix) = template.split_once("%s")?;
    let mut url = String::from(prefix);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            url.push(byte as char);
        } else {
            write!(url, "%{byte:02X}").ok()?;
        }
    }
    url.push_str(suffix);
    crate::suggestions::remember(input);
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Apartment;

    #[test]
    fn address_input() {
        let _apartment = Apartment::init().unwrap();
        assert_eq!(
            resolve(" example.org/path ").unwrap(),
            "https://example.org/path"
        );
        assert_eq!(
            resolve("a & б").unwrap(),
            "https://www.google.com/search?q=a%20%26%20%D0%B1"
        );
        for bad in [
            "javascript:alert(1)",
            "file:///c:/",
            "https://user@site.org",
            "data:text/plain,x",
            "",
        ] {
            assert!(resolve(bad).is_none());
        }
    }
    #[test]
    fn builtin_search_templates() {
        use crate::settings::Search::*;
        let _apt = Apartment::init().unwrap();
        for (engine, host) in [
            (Google, "www.google.com"),
            (Bing, "www.bing.com"),
            (DuckDuckGo, "duckduckgo.com"),
            (Yandex, "yandex.ru"),
            (Brave, "search.brave.com"),
        ] {
            let template = engine.template("");
            assert!(valid_template(template));
            assert!(template.starts_with(&format!("https://{host}/")));
        }
    }
    #[test]
    fn template_validation() {
        let _apt = Apartment::init().unwrap();
        assert!(valid_template("https://example.org/find?q=%s&lang=ru"));
        for bad in [
            "https://%s.example.org/",
            "https://example.org/",
            "https://example.org/?q=%s%s",
            "https://u@site.org/%s",
            "javascript:%s",
        ] {
            assert!(!valid_template(bad))
        }
    }
    #[test]
    fn defaults_to_home() {
        assert_eq!(startup_url(None).unwrap(), HOME);
    }

    #[test]
    fn keeps_valid_urls_intact() {
        let _apartment = Apartment::init().unwrap();
        for url in [
            HOME,
            "http://127.0.0.1:8080/a?b=c#d",
            "HTTPS://example.org/a%20b",
            "https://[::1]/",
        ] {
            assert_eq!(startup_url(Some(url.into())).unwrap(), url);
        }
    }

    #[test]
    fn rejects_invalid_or_non_web_targets() {
        let _apartment = Apartment::init().unwrap();
        for url in [
            "",
            "file:///C:/test",
            "javascript:alert(1)",
            "data:text/html,test",
            "https:///bad",
            "https://a:b@host/",
            "https://bad host/",
            "http://:80/",
            "https://host/\n",
            "https://host\\path",
            "https://host:99999/",
        ] {
            assert!(startup_url(Some(url.into())).is_err(), "{url}");
        }
    }
}

#[test]
fn registered_html_only() {
    let temp = tempfile::tempdir().unwrap();
    for name in ["file test.html", "site.htm", "file.exe"] {
        let path = temp.path().join(name);
        std::fs::write(&path, "example").unwrap();
        let url = startup_url(Some(path.into_os_string()));
        assert_eq!(url.is_ok(), !name.ends_with("exe"));
    }
    assert!(startup_url(Some("file:///C:/test.html".into())).is_err());
}
