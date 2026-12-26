use super::{State, layout::Layout};
use crate::animation::{self, COLOR, MEDIUM, PRESS, SHORT, SWITCH, Tween};
use std::{collections::HashMap, time::Instant};

struct Tab {
    selected: Tween,
    enter: Tween,
    hot: Tween,
    close: Tween,
}

pub(super) struct Motion {
    pub enabled: bool,
    dark: Tween,
    pub toast: Tween,
    pub shift: Tween,
    pub close_x: f32,
    last: Vec<(usize, f32)>,
    tabs: HashMap<usize, Tab>,
    buttons: [(Tween, Tween); 13],
    bar: HashMap<super::layout::Button, (Tween, Tween)>,
    pub running: bool,
}
impl Motion {
    pub fn new(dark: bool) -> Self {
        let now = Instant::now();
        let zero = Tween::new(now, 0.);
        Self {
            enabled: animation::enabled(),
            toast: zero,
            shift: zero,
            close_x: 0.,
            last: Vec::new(),
            dark: Tween::new(now, dark as u8 as f32),
            tabs: HashMap::new(),
            buttons: [(zero, zero); 13],
            bar: HashMap::new(),
            running: false,
        }
    }
    pub fn preferences_changed(&mut self) {
        self.enabled = animation::enabled()
    }
    pub fn advance(&mut self, state: &State, layout: &Layout) -> f32 {
        let now = Instant::now();
        let duration = |ms| if self.enabled { ms } else { 0 };
        self.running = self
            .dark
            .advance(now, state.dark as u8 as f32, duration(COLOR));
        for ((hover, press), (button, _)) in self.buttons.iter_mut().zip(layout.buttons) {
            let hot = (state.menu_open && button == super::layout::Button::Menu)
                || (state.hovered == Some(button) && state.enabled(button));
            self.running |= hover.advance(now, hot as u8 as f32, duration(SHORT));
            self.running |= press.advance(
                now,
                (hot && state.pressed == Some(button)) as u8 as f32,
                duration(PRESS),
            );
        }
        self.bar.retain(|button, (hover, press)| {
            let hot = state.hovered == Some(*button);
            self.running |= hover.advance(now, hot as u8 as f32, duration(SHORT));
            self.running |= press.advance(
                now,
                (hot && state.pressed == Some(*button)) as u8 as f32,
                duration(PRESS),
            );
            hot || hover.value > 0. || press.value > 0.
        });
        if let Some(
            b @ (super::layout::Button::Mark(_)
            | super::layout::Button::Folder(_)
            | super::layout::Button::Overflow),
        ) = state.hovered
            && let std::collections::hash_map::Entry::Vacant(slot) = self.bar.entry(b)
        {
            let mut hover = Tween::new(now, 0.);
            self.running |= hover.advance(now, 1., duration(SHORT));
            slot.insert((hover, Tween::new(now, 0.)));
        }
        self.running |= self
            .toast
            .advance(now, state.confirmation as u8 as f32, duration(SWITCH));
        if let Some((_, x)) = self
            .last
            .iter()
            .find(|(id, _)| state.tabs.index(*id).is_none())
        {
            self.shift = Tween::new(now, 1.);
            self.close_x = *x;
        }
        self.last.clear();
        self.running |= self.shift.advance(now, 0., duration(SWITCH));
        let visible = &state.tabs.pages
            [layout.first..(layout.first + layout.count).min(state.tabs.pages.len())];
        let initial = self.tabs.is_empty();
        self.tabs
            .retain(|id, _| visible.iter().any(|p| p.id == *id));
        for (offset, page) in visible.iter().enumerate() {
            let active = (layout.first + offset == state.tabs.active) as u8 as f32;
            let tab = self.tabs.entry(page.id).or_insert_with(|| Tab {
                hot: Tween::new(now, 0.),
                close: Tween::new(now, 0.),
                selected: Tween::new(now, if initial { active } else { 0. }),
                enter: Tween::new(now, initial as u8 as f32),
            });
            let i = layout.first + offset;
            self.last.push((page.id, layout.tab_rect(i).left));
            use super::layout::Button;
            let close = state.hovered == Some(Button::TabClose(i));
            let hot = close || state.hovered == Some(Button::Tab(i));
            self.running |= tab.hot.advance(now, hot as u8 as f32, duration(SHORT));
            self.running |= tab.close.advance(now, close as u8 as f32, duration(SHORT));
            self.running |= tab.selected.advance(now, active, duration(SWITCH));
            self.running |= tab.enter.advance(now, 1., duration(MEDIUM));
        }
        self.dark.value
    }
    pub fn tab(&self, id: usize) -> (f32, f32) {
        let tab = &self.tabs[&id];
        (tab.selected.value, tab.enter.value)
    }
    pub fn hover(&self, id: usize) -> (f32, f32) {
        let t = &self.tabs[&id];
        (t.hot.value, t.close.value)
    }
    pub fn bar(&self, button: super::layout::Button) -> (f32, f32) {
        self.bar
            .get(&button)
            .map_or((0., 0.), |(h, p)| (h.value, p.value))
    }
    pub fn button(&self, index: usize) -> (f32, f32) {
        let (h, p) = self.buttons[index];
        (h.value, p.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::layout::Button;
    #[test]
    fn disabling_motion_finishes_all_tracks_and_drops_closed_tabs() {
        let _apartment = crate::app::Apartment::init().unwrap();
        let mut state = State::default();
        let first = state.tabs.insert(0, "https://example.org/".into());
        let mut motion = Motion::new(false);
        motion.enabled = true;
        motion.advance(&state, &state.layout(1200, 96));
        assert!(!motion.running);
        let second = state.tabs.insert(1, "https://example.com/".into());
        state.dark = true;
        state.hovered = Some(Button::NewTab);
        state.pressed = state.hovered;
        motion.advance(&state, &state.layout(1200, 96));
        assert!(motion.running);
        state.tabs.close(0);
        motion.enabled = false;
        assert_eq!(motion.advance(&state, &state.layout(1200, 96)), 1.);
        assert!(!motion.tabs.contains_key(&first));
        assert_eq!(motion.tab(second), (1., 1.));
        assert_eq!(motion.button(0), (1., 1.));
        assert!(!motion.running);
    }
}
