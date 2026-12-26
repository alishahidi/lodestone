//! The library of a workspace as files: what a project gets, and how it comes together with what is there.
//!
//! How Claude Code reads each of these files is measured, not guessed: see decision D57. How they are
//! merged, and what is kept, is decision D60.

mod apply;
mod effective;
mod files;
mod form;
mod front;
mod json;
mod look;
mod merge;
mod order;
mod part;
mod pull;
mod secret;
mod session;
mod source;

pub use apply::{Applied, Choice, LibraryError, ProjectLibrary, Uncommitted, Undone};
pub use effective::{Instruction, InstructionFrom};
pub use files::{project_files, Content, LibraryFile, ProjectFiles};
pub use look::{FileLook, Look};
pub use merge::FileState;
pub use pull::PullTo;
pub use secret::{find_secret, holds_secret};
pub use session::{session_servers, Given, SessionLibrary};
pub use source::{
    beside_library, draft_pack, folder_above, for_pack, look_at, place_of, take, write_pack,
    Finding, FindingKind, Found, FoundLook, FoundState, KnownHere, LookBeside, PackDraft,
    SourceLook,
};
