//! Checks a roadmap file and prints what is wrong with it:
//!
//! ```bash
//! cargo run -p lodestone-planner --example check_plan crates/lodestone-planner/examples/plans/broken.json
//! ```

use std::process::ExitCode;

use lodestone_domain::JobSize;
use lodestone_planner::answer::read_roadmap;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Give the path of a roadmap file.");
        return ExitCode::FAILURE;
    };
    let json = match std::fs::read_to_string(&path) {
        Ok(json) => json,
        Err(e) => {
            eprintln!("Cannot read {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    match read_roadmap(&json, JobSize::Large) {
        Ok(plan) => {
            println!(
                "The plan is good: {} milestones, {} tasks, about {} tokens.",
                plan.milestones.len(),
                plan.tasks().count(),
                plan.token_estimate
            );
            ExitCode::SUCCESS
        }
        Err(rejected) => {
            println!("{rejected}");
            ExitCode::FAILURE
        }
    }
}
