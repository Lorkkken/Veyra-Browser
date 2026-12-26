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
    Security,
    Star,
    Downloads,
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
}

impl Layout {
    pub fn new(width_px: i32, dpi: u32, total: usize, active: usize) -> Self {
        use Button::*;
        let scale = dpi as f32 / BASE_DPI;
        let width = width_px as f32 / scale;
        let caption = width - CAPTION * 3.;
        let space = (caption - TAB_START - STEP * 2.).max(1.);
        let count = total
            .max(1)
            .min(((space + GAP) / (MIN_TAB_WIDTH + GAP)) as usize)
            .max(1);
        let first = (active + 1).saturating_sub(count);
        let tab_width =
            ((space + GAP) / count as f32 - GAP).clamp(MIN_TAB_WIDTH, TAB_WIDTH.min(MAX_TAB_WIDTH));
        let tab = rect(TAB_START, (STRIP - TAB_HEIGHT) / 2., tab_width, TAB_HEIGHT);
        let y = STRIP + TOOLBAR / 2.;
        let address_x = EDGE + STEP * 3.;
        let actions = width - EDGE - STEP * 4. + GAP;
        let address = rect(
            address_x,
            y - ADDRESS_HEIGHT / 2.,
            actions - address_x - GAP,
            ADDRESS_HEIGHT,
        );
        let tool = |x| rect(x, y - BUTTON / 2., BUTTON, BUTTON);
        let top = |x| rect(x, (STRIP - NEW_TAB) / 2., NEW_TAB, NEW_TAB);
        let system = |x| rect(x, 0., CAPTION, STRIP);
        let buttons = [
            (NewTab, top(TAB_START + count as f32 * (tab_width + GAP))),
            (
                TabList,
                if total > count {
                    top(caption - STEP)
                } else {
                    Rect::default()
                },
            ),
            (Minimize, system(caption)),
            (Maximize, system(caption + CAPTION)),
            (Close, system(width - CAPTION)),
            (Back, tool(EDGE)),
            (Forward, tool(EDGE + STEP)),
            (Reload, tool(EDGE + STEP * 2.)),
            (Star, tool(address.right - BUTTON - GAP)),
            (Downloads, tool(actions)),
            (Security, tool(actions + STEP)),
            (Extensions, tool(actions + STEP * 2.)),
            (Menu, tool(width - EDGE - BUTTON)),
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
        }
    }

    pub fn address_text(&self) -> Rect {
        Rect {
            left: self.address.left + M,
            right: self.address.right - STEP - GAP,
            ..self.address
        }
    }
    pub fn bookmarks(&mut self, items: &[(Button, f32)]) {
        let mut x = EDGE;
        for (i, &(button, width)) in items.iter().enumerate() {
            let reserve = if i + 1 == items.len() { 0. } else { XL + GAP };
            if x + width + reserve > self.width - EDGE {
                self.bar.push((
                    Button::Overflow,
                    rect(self.width - EDGE - XL, HEADER + (BAR - XL) / 2., XL, XL),
                ));
                break;
            }
            self.bar
                .push((button, rect(x, HEADER + (BAR - XL) / 2., width, XL)));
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
                .min(self.count - 1)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Button> {
        let i = self.index(x);
        let r = self.tab_rect(i);
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
            let close = Self::close(r);
            return Some(
                if x >= close.left && x < close.right && y >= close.top && y < close.bottom {
                    Button::TabClose(i)
                } else {
                    Button::Tab(i)
                },
            );
        }
        self.buttons
            .iter()
            .chain(&self.bar)
            .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_bounds_and_bar_overflow() {
        for dpi in [96, 120, 144, 192, 240] {
            let mut l = Layout::new(pixels(800., dpi), dpi, 50, 42);
            assert!((MIN_TAB_WIDTH..=MAX_TAB_WIDTH).contains(&(l.tab.right - l.tab.left)));
            assert_eq!(l.address.bottom - l.address.top, 34.);
            let star = l
                .buttons
                .iter()
                .find(|(b, _)| *b == Button::Star)
                .unwrap()
                .1;
            assert!(l.address_text().right <= star.left - GAP);
            assert_eq!(l.address_text().left - l.address.left, 12.);
            assert_eq!(HEADER + BAR, 112.);
            assert_eq!(HEADER, 84.);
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
            assert_eq!(one.tab.right - one.tab.left, 180.);
            assert_eq!(one.tab.bottom - one.tab.top, 32.);
            assert_eq!(one.buttons[0].1.right - one.buttons[0].1.left, 28.);
        }
    }

    #[test]
    fn controls_fit_and_hit_at_multiple_scales() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            for width in [MIN_WIDTH - 20., WIDTH, 1920.] {
                let layout = Layout::new(pixels(width, dpi), dpi, 1, 0);
                assert!(layout.address.right - layout.address.left > BUTTON * 3.);
                for (i, (button, r)) in layout.buttons.iter().enumerate() {
                    if *button == Button::TabList {
                        continue;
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
