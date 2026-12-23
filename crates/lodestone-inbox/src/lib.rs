//! The Inbox: reads what somebody drops, and turns it into proposals for the library and the projects.
//! Nothing is taken over before the user has accepted it.

mod gather;
mod known;
mod read;

pub use gather::{gather, Dropped, GatherError};
pub use read::{Inbox, InboxError};
