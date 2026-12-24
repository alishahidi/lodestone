//! Scheduler and task loop: runs, verifies, retries and commits tasks.

pub mod checkpoints;
pub mod circles;
pub mod commands;
pub mod context;
pub mod decide;
pub mod detect;
mod drift;
mod goback;
pub mod guard;
pub mod news;
mod pictures;
pub mod proof;
pub mod recover;
mod review;
pub mod run;
pub mod schedule;
pub mod scope;
mod steer;
pub mod stop;
mod together;
pub mod verify;
