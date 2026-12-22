//! What a task is told about its project: a map of the files, and later the whole packet.
//!
//! Nothing here reads a file or the database. The caller brings the files of a commit.

pub mod map;
pub mod outline;
pub mod purpose;
pub mod secrets;
