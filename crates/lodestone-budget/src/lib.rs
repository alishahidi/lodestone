//! Budgets: what was used against each limit, what that means for the next run, and which cheaper
//! model takes over near a limit. The rules are pure; only [`standing`] reads the database.

mod model;
mod period;
mod rules;
mod standing;

pub use model::{cheaper, family};
pub use period::Period;
pub use rules::{is_over_estimate, level, percent, Level};
pub use standing::{standing, Blocked, LimitUse, Standing};
