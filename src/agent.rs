//! The original cloud agent is unavailable in Veyra.
use crate::{events::UserEvent, tabs::WinId};
use serde_json::Value;
use tao::event_loop::EventLoopProxy;

pub const MAX_BODY: usize = 24 * 1024;
#[derive(Debug)]
pub struct Reply {
    pub win: WinId,
    pub id: u32,
    pub result: Result<Value, String>,
}
pub fn ask(win: WinId, id: u32, _body: String, events: &EventLoopProxy<UserEvent>) {
    let _ = events.send_event(UserEvent::Agent(Reply {
        win,
        id,
        result: Err("off".into()),
    }));
}
