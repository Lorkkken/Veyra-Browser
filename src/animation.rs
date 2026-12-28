use std::time::Instant;
use windows::UI::ViewManagement::UISettings;

// Material 3 standard easing, shared by Direct2D and internal pages.
const STANDARD: [f32; 4] = [0.2, 0., 0., 1.];
pub const SHORT: u32 = 120;
pub const PRESS: u32 = 90;
pub const SWITCH: u32 = 160;
pub const DECEL: [f32; 4] = [0.05, 0.7, 0.1, 1.];
pub const ACCEL: [f32; 4] = [0.3, 0., 0.8, 0.15];
pub const MEDIUM: u32 = 180;
pub const COLOR: u32 = 200;
pub const FRAME: u32 = 16;
pub const TAB_OPEN: u32 = 220;
pub const TAB_CLOSE: u32 = 200;
pub const TAB_RESIZE: u32 = 240;
pub const ADDRESS_FOCUS: u32 = 180;
pub const POPUP_OPEN: u32 = 240;
pub const POPUP_CLOSE: u32 = 180;
pub const CARD_ENTER: u32 = 220;
pub const CARD_EXIT: u32 = 200;
pub const DOWNLOAD_START: u32 = 360;
pub fn download_pulse(elapsed: f32) -> f32 {
    let t = (elapsed / DOWNLOAD_START as f32).clamp(0., 1.);
    let ease_out = |x: f32| 1. - (1. - x).powi(3);
    if t < 0.5 {
        ease_out(2. * t)
    } else {
        1. - ease_out(2. * t - 1.)
    }
}
pub const PROGRESS: u32 = 180;
pub const DRAG: u32 = 200;
pub const POPUP_OFFSET: f32 = 8.;
pub const POPUP_SCALE: f32 = 0.98;

pub fn enabled() -> bool {
    UISettings::new()
        .and_then(|s| s.AnimationsEnabled())
        .unwrap_or(false)
}

pub fn css() -> String {
    let [a, b, c, d] = STANDARD;
    let [e, f, g, h] = DECEL;
    let [i, j, k, l] = ACCEL;
    format!(
        ":root {{--ease:cubic-bezier({a},{b},{c},{d});--short:{SHORT}ms;--medium:{MEDIUM}ms;--long:{COLOR}ms;--press:{PRESS}ms;--switch:{SWITCH}ms;--enter:cubic-bezier({e},{f},{g},{h});--exit:cubic-bezier({i},{j},{k},{l});--popup-open:{POPUP_OPEN}ms;--popup-close:{POPUP_CLOSE}ms;--popup-scale:{POPUP_SCALE};--card-enter:{CARD_ENTER}ms;--card-exit:{CARD_EXIT}ms;--progress:{PROGRESS}ms;--drag:{DRAG}ms;}}\n{}",
        include_str!("motion.css")
    )
}

pub fn curve_at(x: f32, points: [f32; 4]) -> f32 {
    if x <= 0. || x >= 1. {
        return x.clamp(0., 1.);
    }
    let [a, b, c, d] = points;
    let curve = |t: f32, p: f32, q: f32| {
        let u = 1. - t;
        3. * u * t * (u * p + t * q) + t * t * t
    };
    // Invert the x coordinate so timing matches CSS even on dropped frames.
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..14 {
        let t = (lo + hi) * 0.5;
        if curve(t, a, c) < x { lo = t } else { hi = t }
    }
    curve((lo + hi) * 0.5, b, d)
}

#[derive(Clone, Copy)]
pub struct Tween {
    start: Instant,
    from: f32,
    to: f32,
    ms: u32,
    curve: [f32; 4],
    pub value: f32,
}
impl Tween {
    pub fn new(now: Instant, value: f32) -> Self {
        Self {
            start: now,
            from: value,
            to: value,
            ms: 1,
            curve: STANDARD,
            value,
        }
    }
    pub fn advance(&mut self, now: Instant, target: f32, ms: u32) -> bool {
        self.advance_with(now, target, ms, STANDARD)
    }

    pub fn advance_with(&mut self, now: Instant, target: f32, ms: u32, curve: [f32; 4]) -> bool {
        if ms == 0 {
            *self = Self::new(now, target);
            return false;
        }
        if self.from != self.to {
            let t =
                now.saturating_duration_since(self.start).as_secs_f32() * 1000. / self.ms as f32;
            if t >= 1. {
                self.value = self.to;
                self.from = self.to
            } else {
                self.value = self.from + (self.to - self.from) * curve_at(t, self.curve)
            }
        }
        if target != self.to {
            self.from = self.value;
            self.to = target;
            self.start = now;
            self.ms = ms;
            self.curve = curve;
        }
        self.from != self.to
    }
}
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    if t <= 0. {
        return a;
    }
    if t >= 1. {
        return b;
    }
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn standard_is_monotone_and_bounded() {
        let ease = |x| curve_at(x, STANDARD);
        assert_eq!(ease(0.), 0.);
        assert_eq!(ease(1.), 1.);
        for n in 1..=1000 {
            assert!(ease(n as f32 / 1000.) >= ease((n - 1) as f32 / 1000.))
        }
        assert!((ease(0.5) - 0.878).abs() < 0.002)
    }
    #[test]
    fn retarget_preserves_value_and_stops() {
        let now = Instant::now();
        let mid = now + Duration::from_millis(50);
        let mut t = Tween::new(now, 0.);
        assert!(t.advance(now, 1., SHORT));
        assert!(t.advance(mid, 1., SHORT));
        let value = t.value;
        assert!(t.advance(mid, 0., SHORT));
        assert_eq!(value, t.value);
        assert!(!t.advance(mid + Duration::from_millis(121), 0., SHORT));
        assert_eq!(t.value, 0.);
        assert!(!t.advance(mid, 1., 0));
        assert_eq!(t.value, 1.);
        assert_eq!(mix(0, 0xffffff, 0.5), 0x808080);
    }

    #[test]
    fn reversing_a_transition_samples_its_original_duration_and_easing() {
        let start = Instant::now();
        let mut tween = Tween::new(start, 0.);
        tween.advance_with(start, 1., POPUP_OPEN, DECEL);
        let mid = start + Duration::from_millis(u64::from(POPUP_OPEN) / 2);
        assert!(tween.advance_with(mid, 0., POPUP_CLOSE, ACCEL));
        assert_eq!(tween.value, curve_at(0.5, DECEL));
        assert!(!tween.advance_with(
            mid + Duration::from_millis(POPUP_CLOSE.into()),
            0.,
            POPUP_CLOSE,
            ACCEL
        ));
        assert_eq!(tween.value, 0.);
    }
}

#[test]
fn download_pulse_has_a_single_peak() {
    assert_eq!(download_pulse(0.), 0.);
    assert_eq!(download_pulse(180.), 1.);
    assert_eq!(download_pulse(360.), 0.);
    assert_eq!(download_pulse(800.), 0.);
}
