//! Keeps conversations in plain files, one Git repository per space.
//!
//! A [`Home`] is a folder that holds everything Muninn knows:
//!
//! - `registry/people.toml` names every person and agent.
//! - `spaces/NAME/` holds what one exact set of people may know.
//!
//! Every change takes the home's lock, so several programs may use it at once.

mod backup;
mod check;
mod clean;
mod home;
mod import;
mod purge;
mod recall;
mod save;
mod session;
mod space;

pub use backup::{Drill, backup, backups, compare, restore};
pub use check::{Problem, verify};
pub use home::{Home, Locked, Person};
pub use import::{Imported, import};
pub use muninn_disk::secret::scrub;
pub use muninn_disk::{Error, Result};
pub use purge::{Purged, purge, purged_since};
pub use recall::{Recalled, append, log_recall, log_shown};
pub use save::{EPISODE_GAP, NewEntry, Saved, confirm, end, save, save_claimed, settle};
pub use session::{Said, Standing, Visit, one_line, standing};
pub use space::{Member, Space};
