use crate::{navigation, settings};
use serde::{Deserialize, Serialize};
use windows::core::Result;

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct SearchSuggestionProvider {
    #[serde(default)]
    dates: std::collections::BTreeMap<String, u64>,
    recent: Vec<String>,
    sites: Vec<(String, u32)>,
}
impl SearchSuggestionProvider {
    pub fn clear(&mut self, since: u64, search: bool, sites: bool) {
        if search {
            self.recent
                .retain(|v| self.dates.get(v).copied().unwrap_or_default() < since);
        }
        if sites {
            self.sites
                .retain(|(v, _)| self.dates.get(v).copied().unwrap_or_default() < since);
        }
        self.prune();
    }
    fn prune(&mut self) {
        self.dates
            .retain(|k, _| self.recent.contains(k) || self.sites.iter().any(|(v, _)| v == k));
    }
    fn visit(&mut self, site: String) {
        self.dates.insert(site.clone(), crate::updates::now());
        let count = self
            .sites
            .iter()
            .position(|(s, _)| s == &site)
            .map_or(0, |i| self.sites.remove(i).1);
        self.sites.insert(0, (site, count.saturating_add(1)));
        self.sites.truncate(200);
        self.prune();
    }
    fn matches(&self, q: &str, marks: &[settings::Bookmark]) -> Vec<String> {
        let q = q.trim().to_lowercase();
        let mut ranked = Vec::new();
        for (i, s) in self.recent.iter().enumerate() {
            if s.to_lowercase().contains(&q) {
                ranked.push((400 - i.min(50), s))
            }
        }
        for b in marks {
            if b.title.to_lowercase().contains(&q) || b.url.to_lowercase().contains(&q) {
                ranked.push((300, &b.url));
            }
        }
        for (i, (s, n)) in self.sites.iter().enumerate() {
            if s.to_lowercase().contains(&q) {
                ranked.push(((*n).min(100) as usize + 100usize.saturating_sub(i), s))
            }
        }
        ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let mut out = Vec::new();
        for (_, s) in ranked {
            if !out.contains(s) {
                out.push(s.clone())
            }
            if out.len() == 8 {
                break;
            }
        }
        out
    }
}
pub fn suggest(q: &str) -> Vec<String> {
    settings::read(|p| {
        if p.suggestions {
            let mut results = p.history.matches(q, &p.bookmarks);
            let needle = q.to_lowercase();
            for (url, _) in p.visits.iter().rev() {
                if results.len() >= 8 {
                    break;
                }
                if url.to_lowercase().contains(&needle) && !results.contains(url) {
                    results.push(url.clone())
                }
            }
            results
        } else {
            vec![]
        }
    })
}
pub fn visit(url: &str) {
    if !settings::read(|p| p.suggestions) || !navigation::is_web_url(url) {
        return;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.ends_with(".veyra.invalid") || host.len() > 255 {
        return;
    }
    let _ = settings::change(|p| {
        p.history.visit(format!("{scheme}://{host}/"));
        Ok(())
    });
}
pub fn remember(input: &str) {
    if input.len() > 256 || !settings::read(|p| p.suggestions) {
        return;
    }
    let _ = settings::change(|p| {
        p.history.recent.retain(|s| s != input);
        p.history.recent.insert(0, input.to_owned());
        p.history.recent.truncate(50);
        p.history.dates.insert(input.into(), crate::updates::now());
        p.history.prune();
        Ok(())
    });
}
pub fn forget(value: Option<&str>) -> Result<()> {
    settings::change(|p| {
        if let Some(value) = value {
            p.history.recent.retain(|s| s != value);
            p.history.sites.retain(|(s, _)| s != value);
            p.history.prune();
        } else {
            p.history = Default::default();
        }
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_ranking_limit_and_deletion() {
        let mut p = SearchSuggestionProvider::default();
        for i in 0..15 {
            p.visit(format!("https://test{i}.org/"))
        }
        p.visit("https://test0.org/".into());
        p.recent.push("Test phrase".into());
        let out = p.matches("test", &[]);
        assert_eq!(out.len(), 8);
        assert_eq!(out[0], "Test phrase");
        assert_eq!(out[1], "https://test0.org/");
        p.recent.clear();
        assert!(p.matches("phrase", &[]).is_empty());
    }
}
