use super::symbols::Icon;
use crate::animation::Tween;
use std::time::Instant;
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Action {
    Unavailable,
    Suggestion(usize),
    Downloads,
    History,
    Library,
    Settings,
    New,
    Restore,
    Reload(usize),
    Duplicate(usize),
    Close(usize),
    Select(usize),
    Visit(usize),
    VisitNew(usize),
    Edit(usize),
    Delete(usize),
    Group(usize),
    Create,
    Toggle,
}
pub(crate) struct Row {
    pub text: Vec<u16>,
    pub icon: Icon,
    pub enabled: bool,
    pub hover: Tween,
    pub press: Tween,
    pub action: Action,
}
impl Row {
    pub fn new(text: &str, icon: Icon, action: Action) -> Self {
        let zero = Tween::new(Instant::now(), 0.);
        Self {
            text: text.encode_utf16().take(256).collect(),
            icon,
            enabled: action != Action::Unavailable,
            hover: zero,
            press: zero,
            action,
        }
    }
}
