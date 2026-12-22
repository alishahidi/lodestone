//! What a task is told: a map of the project's files, and the whole packet.
//!
//! Nothing here reads a file or the database. The caller brings the files of a commit.

pub mod map;
pub mod outline;
pub mod packet;
pub mod purpose;
pub mod secrets;
