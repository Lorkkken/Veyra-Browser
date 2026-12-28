use super::{
    Page, State,
    layout::{Button, Layout, rect},
};
use crate::animation::{self, COLOR, PRESS, SHORT, SWITCH, Tween};
use crate::theme::metrics::{TAB_HEIGHT, TAB_START};
use crate::theme::{Palette, Scheme};
use std::{collections::HashMap, rc::Rc, time::Instant};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F as Rect;

struct Tab {
    selected: Tween,
    enter: Tween,
    hot: Tween,
    close: Tween,
    x: Tween,
    width: Tween,
    removed: Option<Rc<Page>>,
}

pub(super) struct Motion {
    pub enabled: bool,
    from: Palette,
    scheme: Scheme,
    color: Tween,
    pub toast: Tween,
    pub focus: Tween,
    pub progress: Tween,
    pub progress_alpha: Tween,
    pub pulse: f32,
    pub new_tab_x: Tween,
    last_count: Option<usize>,
    dragged: bool,
    tabs: HashMap<usize, Tab>,
    buttons: [(Tween, Tween); 13],
    bar: HashMap<super::layout::Button, (Tween, Tween)>,
    pub running: bool,
}
impl Motion {
    pub fn new(scheme: Scheme) -> Self {
        let now = Instant::now();
        let zero = Tween::new(now, 0.);
        Self {
            enabled: animation::enabled(),
            toast: zero,
            focus: zero,
            progress: zero,
            progress_alpha: zero,
            pulse: 0.,
            new_tab_x: zero,
            last_count: None,
            dragged: false,
            from: *scheme.palette(),
            scheme,
            color: Tween::new(now, 1.),
            tabs: HashMap::new(),
            buttons: [(zero, zero); 13],
            bar: HashMap::new(),
            running: false,
        }
    }
    pub fn preferences_changed(&mut self) {
        self.enabled = animation::enabled()
    }

    pub fn theme(&self) -> Palette {
        if self.color.value >= 1. {
            return *self.scheme.palette();
        }
        self.from
            .transition(self.scheme.palette(), self.color.value)
    }
    pub fn close_tab(&mut self, page: Page) {
        if self.enabled
            && let Some(tab) = self.tabs.get_mut(&page.id)
        {
            tab.removed = Some(Rc::new(page));
        }
    }

    pub fn advance(&mut self, state: &State, layout: &Layout) -> Palette {
        let now = Instant::now();
        let enabled = self.enabled;
        let duration = |ms| if enabled { ms } else { 0 };
        if state.scheme != self.scheme {
            self.from = self.theme();
            self.scheme = state.scheme;
            self.color = Tween::new(now, 0.);
        }
        self.running = self.color.advance(now, 1., duration(COLOR));
        for ((hover, press), (button, _)) in self.buttons.iter_mut().zip(layout.buttons) {
            let hot = (state.menu_open && button == Button::Menu)
                || (state.downloads_open && button == Button::Downloads)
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
        self.running |= self.focus.advance(
            now,
            state.editing as u8 as f32,
            duration(animation::ADDRESS_FOCUS),
        );
        self.pulse = 0.;
        if enabled && let Some(start) = state.download_started {
            let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.;
            self.running |= elapsed < animation::DOWNLOAD_START as f32;
            self.pulse = animation::download_pulse(elapsed);
        }
        let active = state.download_progress.is_some();
        if let Some(progress) = state.download_progress {
            self.running |= self
                .progress
                .advance(now, progress, duration(animation::PROGRESS));
        } else if self.progress_alpha.value == 0. {
            self.progress = Tween::new(now, 0.);
        }
        self.running |=
            self.progress_alpha
                .advance(now, active as u8 as f32, duration(animation::PROGRESS));

        let visible = &state.tabs.pages
            [layout.first..(layout.first + layout.count).min(state.tabs.pages.len())];
        let count = state.tabs.pages.len();
        let initial = self.last_count.is_none();
        let previous_count = self.last_count.replace(count).unwrap_or(count);
        let dragging = state.drag_x.is_some();
        let geometry_ms = duration(if dragging || self.dragged {
            animation::DRAG
        } else if count > previous_count {
            animation::TAB_OPEN
        } else if count < previous_count {
            animation::TAB_CLOSE
        } else {
            animation::TAB_RESIZE
        });
        self.dragged = dragging;
        self.tabs.retain(|id, tab| {
            if tab.removed.is_some() {
                let ms = duration(animation::TAB_CLOSE);
                self.running |= tab.enter.advance_with(now, 0., ms, animation::ACCEL);
                self.running |= tab.width.advance_with(now, 0., ms, animation::ACCEL);
                return tab.enter.value > 0. && tab.width.value > 0.;
            }
            visible.iter().any(|p| p.id == *id)
        });
        let new_tab_target = layout.buttons[0].1.left;
        let previous_new_tab = self.new_tab_x.value;
        if initial {
            self.new_tab_x = Tween::new(now, new_tab_target);
        }
        self.running |= self.new_tab_x.advance(now, new_tab_target, geometry_ms);
        for (offset, page) in visible.iter().enumerate() {
            let i = layout.first + offset;
            let active = (i == state.tabs.active) as u8 as f32;
            let bounds = layout.tab_rect(i);
            let width = bounds.right - bounds.left;
            let opening = !initial && count > previous_count;
            let entry_x = if opening {
                visible
                    .get(offset + 1)
                    .and_then(|next| self.tabs.get(&next.id))
                    .map_or(previous_new_tab, |next| next.x.value)
                    .min(bounds.right)
            } else {
                bounds.left
            };
            let tab = self.tabs.entry(page.id).or_insert_with(|| Tab {
                hot: Tween::new(now, 0.),
                close: Tween::new(now, 0.),
                selected: Tween::new(now, if opening { 0. } else { active }),
                enter: Tween::new(now, if opening { 0. } else { 1. }),
                x: Tween::new(now, entry_x),
                width: Tween::new(now, if opening { 0. } else { width }),
                removed: None,
            });
            let close = state.hovered == Some(Button::TabClose(i));
            let hot = close || state.hovered == Some(Button::Tab(i));
            self.running |= tab.hot.advance(now, hot as u8 as f32, duration(SHORT));
            self.running |= tab.close.advance(now, close as u8 as f32, duration(SHORT));
            self.running |= tab.selected.advance(now, active, duration(SWITCH));
            self.running |=
                tab.enter
                    .advance_with(now, 1., duration(animation::TAB_OPEN), animation::DECEL);
            if let Some(x) = state.drag_x.filter(|_| active == 1.) {
                tab.x = Tween::new(
                    now,
                    x.clamp(TAB_START, (new_tab_target - width).max(TAB_START)),
                );
            } else {
                self.running |= tab.x.advance(now, bounds.left, geometry_ms);
            }
            self.running |= tab.width.advance(now, width, geometry_ms);
        }
        self.theme()
    }
    pub fn tab(&self, id: usize) -> (f32, f32) {
        let tab = &self.tabs[&id];
        (tab.selected.value, tab.enter.value)
    }
    pub fn hover(&self, id: usize) -> (f32, f32) {
        let t = &self.tabs[&id];
        (t.hot.value, t.close.value)
    }
    pub fn bounds(&self, id: usize, top: f32) -> Option<Rect> {
        self.tabs
            .get(&id)
            .map(|tab| rect(tab.x.value, top, tab.width.value, TAB_HEIGHT))
    }
    pub fn removed(&self) -> Vec<Rc<Page>> {
        self.tabs
            .values()
            .filter_map(|tab| tab.removed.clone())
            .collect()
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
        let mut motion = Motion::new(Scheme::Light);
        motion.enabled = true;
        motion.advance(&state, &state.layout(1200, 96));
        assert!(!motion.running);
        let second = state.tabs.insert(1, "https://example.com/".into());
        state.scheme = Scheme::Dark;
        motion.advance(&state, &state.layout(1200, 96));
        motion.color.value = 0.5;
        let mid = motion.theme();
        state.scheme = Scheme::Veyra;
        assert_eq!(motion.advance(&state, &state.layout(1200, 96)), mid);
        state.hovered = Some(Button::NewTab);
        state.pressed = state.hovered;
        motion.advance(&state, &state.layout(1200, 96));
        assert!(motion.running);
        state.tabs.close(0);
        motion.enabled = false;
        assert_eq!(
            motion.advance(&state, &state.layout(1200, 96)),
            crate::theme::VEYRA
        );
        assert!(!motion.tabs.contains_key(&first));
        assert_eq!(motion.tab(second), (1., 1.));
        assert_eq!(motion.button(0), (1., 1.));
        assert!(!motion.running);
    }
}
