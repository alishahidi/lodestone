//! Runs one planning step with the real Claude Code and shows every try. It spends tokens:
//!
//! ```bash
//! cargo run -p lodestone-planner --example planning_run -- size "Add a dark theme" /path/to/project
//! ```
//!
//! The step is `size`, `questions`, `small`, `medium` or `large`; the last three plan a request
//! of that size. The database is a temporary one.

use std::error::Error;
use std::path::Path;

use lodestone_domain::{JobSize, ProjectSettings};
use lodestone_planner::run::{Planner, PlanningError};
use lodestone_runner::{discovery::find_claude, ClaudeRunner};
use lodestone_store::{NewProject, Store, DB_FILE_NAME};
use serde::Serialize;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [step, request, folder] = args.as_slice() else {
        return Err("Give a step, a request and a project folder.".into());
    };
    let claude = find_claude(None).ok_or("Claude Code was not found.")?;
    let data = tempfile::tempdir()?;
    let store = Store::open(&data.path().join(DB_FILE_NAME)).await?;
    let workspace = store.create_workspace("Example", "").await?;
    let project = store
        .create_project(&NewProject {
            workspace_id: workspace.id,
            name: "example".into(),
            root_path: Path::new(folder).canonicalize()?.display().to_string(),
            stack_hint: String::new(),
            settings: ProjectSettings::default(),
        })
        .await?;

    let planner = Planner::new(ClaudeRunner::new(claude), store.clone(), data.path());
    let answer = match step.as_str() {
        "size" => json(planner.size(&project, request, |_, _| {}).await),
        "questions" => json(planner.questions(&project, request, |_, _| {}).await),
        size => {
            let size: JobSize = size.parse()?;
            json(
                planner
                    .roadmap(&project, request, size, "Nothing yet.", |_, _| {})
                    .await,
            )
        }
    };

    let mut runs = store.list_runs(&project.id, 10).await?;
    runs.reverse();
    for (number, run) in runs.iter().enumerate() {
        let cost = run.usage.cost_usd;
        println!("Run {}: {}, ${cost:.3}", number + 1, run.exit_status);
        if let Some(error) = &run.error {
            println!("{error}");
        }
    }
    println!("\n{}", answer?);
    Ok(())
}

fn json<T: Serialize>(answer: Result<T, PlanningError>) -> Result<String, Box<dyn Error>> {
    Ok(serde_json::to_string_pretty(&answer?)?)
}
