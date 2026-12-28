use crate::theme::metrics::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F as Rect;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Button {
    Tab(usize),
    Address,
    TabClose(usize),
    NewTab,
    TabList,
    Minimize,
    Maximize,
    Close,
    Back,
    Forward,
    Reload,
    Privacy,
    Star,
    Downloads,
    Update,
    SetDefault,
    NotNow,
    Never,
    Mark(usize),
    Folder(usize),
    Overflow,
    Bar,
    Extensions,
    Menu,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

pub fn pixels(dips: f32, dpi: u32) -> i32 {
    (dips * dpi as f32 / BASE_DPI).round() as i32
}

pub struct Layout {
    pub width: f32,
    pub scale: f32,
    pub tab: Rect,
    pub first: usize,
    pub count: usize,
    pub address: Rect,
    pub buttons: [(Button, Rect); 13],
    pub bar: Vec<(Button, Rect)>,
    pub notices: Vec<(Button, Rect)>,
}

impl Layout {
    pub fn new(width_px: i32, dpi: u32, total: usize, active: usize) -> Self {
        use Button::*;
        let scale = dpi as f32 / BASE_DPI;
        let width = width_px as f32 / scale;
        let caption = width - CAPTION * 3.;
        let space = (caption - TAB_START - NEW_TAB - GAP).max(MIN_TAB_WIDTH);
        let capacity = |space: f32| (space / (MIN_TAB_WIDTH + GAP)).floor().max(1.) as usize;
        let overflow = total > capacity(space);
        let space = if overflow {
            space - NEW_TAB - GAP
        } else {
            space
        };
        let count = total.min(capacity(space));
        let first = active
            .min(total.saturating_sub(1))
            .saturating_sub(count.saturating_sub(1));
        let tab_width =
            (space / count.max(1) as f32 - GAP).clamp(MIN_TAB_WIDTH, TAB_WIDTH.min(MAX_TAB_WIDTH));
        let tab = rect(TAB_START, (STRIP - TAB_HEIGHT) / 2., tab_width, TAB_HEIGHT);
        let y = STRIP + TOOLBAR / 2.;
        let address_x = EDGE + TOOL_STEP * 3. - TOOL_GAP + ADDRESS_MARGIN;
        let actions = width - EDGE - TOOL_STEP * 4. + TOOL_GAP;
        let address = rect(
            address_x,
            y - ADDRESS_HEIGHT / 2.,
            actions - address_x - ADDRESS_MARGIN,
            ADDRESS_HEIGHT,
        );
        let tool = |x| rect(x, y - TOOL_HEIGHT / 2., TOOL_WIDTH, TOOL_HEIGHT);
        let top = |x| rect(x, (STRIP - NEW_TAB) / 2., NEW_TAB, NEW_TAB);
        let system = |x| rect(x, 0., CAPTION, STRIP);
        let buttons = [
            (NewTab, top(TAB_START + count as f32 * (tab_width + GAP))),
            (
                TabList,
                if total > count {
                    top(caption - NEW_TAB - GAP)
                } else {
                    Rect::default()
                },
            ),
            (Minimize, system(caption)),
            (Maximize, system(caption + CAPTION)),
            (Close, system(width - CAPTION)),
            (Back, tool(EDGE)),
            (Forward, tool(EDGE + TOOL_STEP)),
            (Reload, tool(EDGE + TOOL_STEP * 2.)),
            (Star, tool(address.right - TOOL_WIDTH - GAP)),
            (Downloads, tool(actions)),
            (Privacy, tool(actions + TOOL_STEP)),
            (Extensions, tool(actions + TOOL_STEP * 2.)),
            (Menu, tool(width - EDGE - TOOL_WIDTH)),
        ];
        Self {
            width,
            scale,
            tab,
            first,
            count,
            address,
            buttons,
            bar: Vec::new(),
            notices: Vec::new(),
        }
    }

    pub fn prompt_height(width: f32) -> f32 {
        if width >= PROMPT_WIDE {
            PROMPT_HEIGHT
        } else {
            PROMPT_STACKED
        }
    }
    pub fn notices(&mut self, update: bool, prompt: bool) {
        if update {
            let width = if self.address.right - self.address.left >= UPDATE_WIDTH + 320. {
                UPDATE_WIDTH
            } else {
                2. * UPDATE_PADDING + L
            };
            let right = self.address.right + ADDRESS_MARGIN;
            self.address.right -= width + TOOL_GAP;
            let star = &mut self
                .buttons
                .iter_mut()
                .find(|(b, _)| *b == Button::Star)
                .unwrap()
                .1;
            star.left -= width + TOOL_GAP;
            star.right -= width + TOOL_GAP;
            self.notices.push((
                Button::Update,
                rect(
                    right - width - TOOL_GAP,
                    STRIP + (TOOLBAR - XXL) / 2.,
                    width,
                    XXL,
                ),
            ));
        }
        if prompt {
            let top = HEADER + if self.bar.is_empty() { 0. } else { BAR };
            let y = top
                + if self.width >= PROMPT_WIDE {
                    L
                } else {
                    PROMPT_STACKED - XXL - M
                };
            let mut end = self.width - L;
            for (button, width) in [
                (Button::Never, 164.),
                (Button::NotNow, 96.),
                (Button::SetDefault, 184.),
            ] {
                self.notices
                    .push((button, rect(end - width, y, width, XXL)));
                end -= width + S;
            }
        }
    }
    pub fn address_text(&self) -> Rect {
        Rect {
            left: self.address.left + M + ADDRESS_ICON + S,
            right: self.address.right - TOOL_WIDTH - 2. * GAP,
            ..self.address
        }
    }
    pub fn bookmarks(&mut self, items: &[(Button, f32)]) {
        let mut x = EDGE;
        for (i, &(button, width)) in items.iter().enumerate() {
            let reserve = if i + 1 == items.len() { 0. } else { BAR + GAP };
            if x + width + reserve > self.width - EDGE {
                self.bar.push((
                    Button::Overflow,
                    rect(self.width - EDGE - BAR, HEADER, BAR, BAR),
                ));
                break;
            }
            self.bar.push((button, rect(x, HEADER, width, BAR)));
            x += width + GAP;
        }
        self.bar
            .push((Button::Bar, rect(0., HEADER, self.width, BAR)));
    }
    pub fn close(tab: Rect) -> Rect {
        rect(
            tab.right - GAP - TAB_CLOSE,
            tab.top + (TAB_HEIGHT - TAB_CLOSE) / 2.,
            TAB_CLOSE,
            TAB_CLOSE,
        )
    }
    pub fn tab_rect(&self, index: usize) -> Rect {
        let width = self.tab.right - self.tab.left;
        rect(
            TAB_START + (index - self.first) as f32 * (width + GAP),
            self.tab.top,
            width,
            TAB_HEIGHT,
        )
    }
    pub fn index(&self, x: i32) -> usize {
        self.first
            + (((x as f32 / self.scale - TAB_START) / (self.tab.right - self.tab.left + GAP))
                as usize)
                .min(self.count.saturating_sub(1))
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Button> {
        let i = self.index(x);
        let r = self.tab_rect(i);
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        if self.count > 0
            && let Some(button) = Self::hit_tab(r, i, x, y)
        {
            return Some(button);
        }
        self.hit_controls(x, y, self.buttons[0].1.left)
    }

    pub fn hit_tab(r: Rect, i: usize, x: f32, y: f32) -> Option<Button> {
        contains(r, x, y).then(|| {
            if r.right - r.left >= MIN_TAB_WIDTH * 0.75 && contains(Self::close(r), x, y) {
                Button::TabClose(i)
            } else {
                Button::Tab(i)
            }
        })
    }

    pub fn hit_controls(&self, x: f32, y: f32, new_tab_x: f32) -> Option<Button> {
        self.buttons
            .iter()
            .chain(&self.notices)
            .chain(&self.bar)
            .find(|(button, r)| {
                let r = if *button == Button::NewTab {
                    rect(new_tab_x, r.top, NEW_TAB, NEW_TAB)
                } else {
                    *r
                };
                contains(r, x, y)
            })
            .map(|(button, _)| *button)
            .or_else(|| {
                (x >= self.address.left
                    && x < self.address.right
                    && y >= self.address.top
                    && y < self.address.bottom)
                    .then_some(Button::Address)
            })
    }
}

fn contains(rect: Rect, x: f32, y: f32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_bounds_and_bar_overflow() {
        for dpi in [96, 120, 144, 192, 240] {
            let mut l = Layout::new(pixels(800., dpi), dpi, 50, 42);
            assert!((MIN_TAB_WIDTH..=MAX_TAB_WIDTH).contains(&(l.tab.right - l.tab.left)));
            assert_eq!(l.address.bottom - l.address.top, 36.);
            let star = l
                .buttons
                .iter()
                .find(|(b, _)| *b == Button::Star)
                .unwrap()
                .1;
            assert!(l.address_text().right <= star.left - GAP);
            assert_eq!(l.address_text().left - l.address.left, M + ADDRESS_ICON + S);
            assert_eq!(HEADER + BAR, 114.);
            assert_eq!(HEADER, 86.);
            l.bookmarks(&(0..10).map(|i| (Button::Mark(i), 130.)).collect::<Vec<_>>());
            assert_eq!(l.bar[l.bar.len() - 2].0, Button::Overflow);
            assert_eq!(
                l.hit(pixels(EDGE + M, dpi), pixels(HEADER + BAR / 2., dpi)),
                Some(Button::Mark(0))
            );
            assert_eq!(
                l.hit(pixels(800. - EDGE - M, dpi), pixels(HEADER + BAR / 2., dpi)),
                Some(Button::Overflow)
            );
            assert_eq!(l.hit(pixels(EDGE, dpi), pixels(HEADER + BAR, dpi)), None);
            let one = Layout::new(pixels(800., dpi), dpi, 1, 0);
            assert_eq!(one.tab.right - one.tab.left, 192.);
            assert_eq!(one.tab.bottom - one.tab.top, 36.);
            assert_eq!(one.buttons[0].1.right - one.buttons[0].1.left, 32.);
        }
    }

    #[test]
    fn controls_fit_and_hit_at_multiple_scales() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            for width in [MIN_WIDTH - 20., WIDTH, 1920.] {
                let layout = Layout::new(pixels(width, dpi), dpi, 1, 0);
                assert!(layout.address.right - layout.address.left > TOOL_WIDTH * 3.);
                let tab = layout.tab_rect(0);
                let close = Layout::close(tab);
                assert_eq!(close.right - close.left, 28.);
                assert_eq!(close.bottom - close.top, 28.);
                assert_eq!(close.top + close.bottom, tab.top + tab.bottom);
                assert_eq!(
                    layout.hit(pixels(close.left + 14., dpi), pixels(STRIP / 2., dpi)),
                    Some(Button::TabClose(0))
                );
                for (i, (button, r)) in layout.buttons.iter().enumerate() {
                    if *button == Button::TabList {
                        continue;
                    }
                    assert!(r.right - r.left >= 28. && r.bottom - r.top >= 28.);
                    if r.top >= STRIP {
                        assert_eq!(r.top + r.bottom, layout.address.top + layout.address.bottom);
                    }
                    assert!(r.left >= 0. && r.right <= layout.width && r.bottom <= HEADER);
                    assert_eq!(
                        layout.hit(
                            pixels((r.left + r.right) / 2., dpi),
                            pixels((r.top + r.bottom) / 2., dpi)
                        ),
                        Some(*button)
                    );
                    for (_, other) in &layout.buttons[i + 1..] {
                        assert!(
                            r.right <= other.left
                                || r.left >= other.right
                                || r.bottom <= other.top
                                || r.top >= other.bottom
                        );
                    }
                }
                assert_eq!(layout.hit(0, pixels(HEADER, dpi)), None);
            }
        }
    }
}

#[test]
fn notices_fit_and_hit() {
    for dpi in [96, 120, 144, 168, 192] {
        for width in [540., 760., 1000., 1200.] {
            let mut l = Layout::new(pixels(width, dpi), dpi, 1, 0);
            l.notices(true, true);
            assert!(l.address_text().right > l.address_text().left);
            for (index, &(button, b)) in l.notices.iter().enumerate() {
                assert!(b.left >= 0. && b.right <= l.width && b.bottom - b.top == 32.);
                assert_eq!(
                    l.hit(
                        pixels((b.left + b.right) / 2., dpi),
                        pixels((b.top + b.bottom) / 2., dpi)
                    ),
                    Some(button)
                );
                if button == Button::Update {
                    assert!(b.left > l.address.right);
                    assert_eq!(
                        b.right - b.left,
                        if width == 540. { 36. } else { UPDATE_WIDTH }
                    );
                }
                for &(_, r) in l.buttons.iter().chain(&l.notices[index + 1..]) {
                    assert!(
                        r.right <= b.left
                            || r.left >= b.right
                            || r.bottom <= b.top
                            || r.top >= b.bottom
                    );
                }
            }
        }
    }
}
