//! The library of a workspace as files: what a project gets, and how it comes together with what is there.
//!
//! How Claude Code reads each of these files is measured, not guessed: see decision D57. How they are
//! merged, and what is kept, is decision D60.

mod apply;
mod files;
mod form;
mod json;
mod look;
mod merge;
mod order;
mod part;
mod pull;
mod secret;

pub use apply::{Applied, Choice, LibraryError, ProjectLibrary, Uncommitted, Undone};
pub use files::{project_files, session_servers, Content, LibraryFile, ProjectFiles};
pub use look::{FileLook, Look};
pub use merge::FileState;
pub use pull::PullTo;
pub use secret::find_secret;
