//! Local diagnostics support. No feedback service is contacted.
use crate::events::UserEvent;
use std::path::Path;
use tao::event_loop::EventLoopProxy;
#[derive(Debug, serde::Serialize)]
pub struct View {}
pub fn listen(_root: &Path, _events: EventLoopProxy<UserEvent>) {}
pub fn list() -> Vec<View> {
    Vec::new()
}
pub fn seen(_ids: &[String]) {}
pub(crate) fn parse_utc(s: &str) -> Option<u64> {
    let n: Vec<u64> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    let [y, mo, d, h, mi, sec] = n[..] else {
        return None;
    };
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Дни от 1970-01-01 по григорианскому календарю (алгоритм Хиннанта).
    let y = y as i64 - i64::from(mo <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo as i64 + 9) % 12) + 2) / 5 + d as i64 - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400 + (h * 3600 + mi * 60 + sec) as i64).ok()
}
