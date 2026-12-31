//! The tools that one agent gets, whichever way it reaches Muninn.

mod memory;
mod server;
mod tools;

use std::time::{SystemTime, UNIX_EPOCH};

use muninn_transcript::Timestamp;

pub use memory::Memory;
pub use server::{
    CURRENT, Fault, NO_METHOD, NOT_A_REQUEST, NOT_JSON, OLDER, Server, Stopped, UNSUPPORTED,
    VERSION_KEY, reply,
};

/// This moment.
pub fn now() -> Timestamp {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH);
    let seconds = seconds.unwrap_or_default().as_secs();
    Timestamp::from_unix(i64::try_from(seconds).unwrap_or(i64::MAX))
}
