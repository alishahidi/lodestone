//! The library of a workspace as files: what a project would get, before anything is written.
//!
//! How Claude Code reads each of these files is measured, not guessed: see decision D57. Applying them
//! to a project, with what is there already, comes on top of this.

mod files;
mod form;
mod order;
mod secret;

pub use files::{project_files, Content, LibraryFile, ProjectFiles};
pub use secret::find_secret;
