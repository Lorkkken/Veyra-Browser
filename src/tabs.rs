use crate::ui::Page;
#[derive(Default)]
pub struct Tabs {
    pub pages: Vec<Page>,
    pub active: usize,
    next: usize,
    pub closed: Vec<(usize, String)>,
}

impl Tabs {
    pub fn insert(&mut self, position: usize, url: String) -> usize {
        self.next += 1;
        let mut page = Page::default();
        page.id = self.next;
        page.source(&url);
        self.active = position.min(self.pages.len());
        self.pages.insert(self.active, page);
        self.next
    }
    pub fn current(&self) -> Option<&Page> {
        self.pages.get(self.active)
    }
    pub fn index(&self, id: usize) -> Option<usize> {
        self.pages.iter().position(|p| p.id == id)
    }
    pub fn close(&mut self, index: usize) -> Page {
        let page = self.pages.remove(index);
        if self.closed.len() == 25 {
            self.closed.remove(0);
        }
        self.closed.push((index, page.url.clone()));
        if index < self.active || self.active == self.pages.len() {
            self.active = self.active.saturating_sub(1);
        }
        page
    }
    pub fn drag(&mut self, to: usize) {
        if to != self.active && to < self.pages.len() {
            let page = self.pages.remove(self.active);
            self.pages.insert(to, page);
            self.active = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder_close_and_reopen() {
        let mut tabs = Tabs::default();
        let a = tabs.insert(0, "https://a.org/".into());
        let b = tabs.insert(1, "https://b.org/".into());
        tabs.drag(0);
        assert_eq!(tabs.current().unwrap().id, b);
        tabs.close(0);
        assert_eq!(tabs.current().unwrap().id, a);
        let (i, url) = tabs.closed.pop().unwrap();
        let new = tabs.insert(i, url);
        assert_ne!(new, b);
        assert_eq!(tabs.index(b), None);
        assert_eq!(tabs.current().unwrap().url, "https://b.org/");
        tabs.close(1);
        assert_eq!(tabs.current().unwrap().id, new);
    }
}
