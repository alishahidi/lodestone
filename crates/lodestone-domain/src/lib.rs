//! Pure domain types, statuses and state machines for Lodestone. No IO, no async.
//!
//! All business rules that do not need IO live here so they can be unit
//! tested in isolation: status transitions, task readiness, plan checks and
//! settings defaults, and which files a task may change.

pub mod entities;
pub mod enums;
pub mod keys;
pub mod packet;
pub mod plan;
pub mod purposes;
pub mod readiness;
pub mod scope;
pub mod settings;
pub mod state;
pub mod tokens;
pub mod verify;
pub mod watch;

pub use entities::*;
pub use enums::*;
pub use settings::{BudgetRules, ProjectSettings, VerifyCommands, MODEL_LADDER};
pub use state::TransitionError;
