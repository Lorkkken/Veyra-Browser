use std::time::Instant;
use windows::UI::ViewManagement::UISettings;

// Material 3 standard easing, shared by Direct2D and internal pages.
const STANDARD: [f32; 4] = [0.2, 0., 0., 1.];
pub const SHORT: u32 = 100;
pub const PRESS: u32 = 80;
pub const SWITCH: u32 = 150;
pub const DIALOG: u32 = 200;
pub const DECEL: [f32; 4] = [0.05, 0.7, 0.1, 1.];
pub const ACCEL: [f32; 4] = [0.3, 0., 0.8, 0.15];
pub const MEDIUM: u32 = 180;
pub const COLOR: u32 = 120;
pub const FRAME: u32 = 16;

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
        ":root {{--ease:cubic-bezier({a},{b},{c},{d});--short:{SHORT}ms;--medium:{MEDIUM}ms;--long:{COLOR}ms;--press:{PRESS}ms;--switch:{SWITCH}ms;--dialog-open:{DIALOG}ms;--enter:cubic-bezier({e},{f},{g},{h});--exit:cubic-bezier({i},{j},{k},{l});}}\n{}",
        include_str!("motion.css")
    )
}

fn ease(x: f32) -> f32 {
    curve_at(x, STANDARD)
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
    pub value: f32,
}
impl Tween {
    pub fn new(now: Instant, value: f32) -> Self {
        Self {
            start: now,
            from: value,
            to: value,
            value,
        }
    }
    pub fn advance(&mut self, now: Instant, target: f32, ms: u32) -> bool {
        if ms == 0 {
            *self = Self::new(now, target);
            return false;
        }
        if self.from != self.to {
            let t = now.saturating_duration_since(self.start).as_secs_f32() * 1000. / ms as f32;
            if t >= 1. {
                self.value = self.to;
                self.from = self.to
            } else {
                self.value = self.from + (self.to - self.from) * ease(t)
            }
        }
        if target != self.to {
            self.from = self.value;
            self.to = target;
            self.start = now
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
}
