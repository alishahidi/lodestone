//! A whole plan with the real Claude Code, on a copy of a real project. It spends tokens, so it runs only
//! when it is asked for:
//!
//! ```bash
//! LODESTONE_REAL_PROJECT=/path/to/project LODESTONE_REAL_REQUEST="What to build" \
//!   cargo test -p lodestone-app --test real_plan_test -- --ignored --nocapture
//! ```
//!
//! With `LODESTONE_REAL_KILL=2`, Lodestone is killed while the second task is worked on, and goes on.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use lodestone_app_lib::commands::{approval, documents, plan, project, task, workspace};
use lodestone_app_lib::state::AppState;
use lodestone_domain::{JobSize, Project, ProjectStatus, Run, Task};
use lodestone_git::Git;
use lodestone_orchestrator::recover::recover;
use lodestone_orchestrator::schedule::WorkEvent;
use lodestone_store::Store;
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Manager, State};

/// The data folder and the project, when this program was started by the test below.
const WORK: &str = "LODESTONE_REAL_WORK";
const LIMIT: Duration = Duration::from_secs(45 * 60);

fn state(app: &App<MockRuntime>) -> State<'_, AppState> {
    app.state()
}

async fn open(dir: &Path) -> App<MockRuntime> {
    let store = Store::open(&dir.join("lodestone.db")).await;
    let app = mock_app();
    app.manage(AppState::new(store.expect("it opens"), dir.to_path_buf()));
    app
}

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Says how it goes, one line for each step.
fn tell(started: Instant) -> impl Fn(WorkEvent) + Send + Sync + 'static {
    move |event| {
        if let WorkEvent::Progress { task_id, progress } = event {
            if progress.activity.is_none() {
                let (at, end) = (started.elapsed().as_secs(), &task_id[task_id.len() - 4..]);
                println!(
                    "{at:>4} s  ..{end} attempt {} {:?}",
                    progress.attempt, progress.step
                );
            }
        }
    }
}

async fn work(app: &App<MockRuntime>, id: &str) {
    let started = task::start_work(&state(app), id, tell(Instant::now())).await;
    started.expect("the work starts");
    assert!(state(app).work.wait(id, LIMIT).await, "it ends in time");
}

/// Plays Lodestone: works on a project until it is killed. Alone it is no test.
#[tokio::test(flavor = "multi_thread")]
async fn a_lodestone_to_kill() {
    let Ok(both) = std::env::var(WORK) else {
        return;
    };
    let (dir, id) = both.split_once('|').expect("two parts");
    work(&open(Path::new(dir)).await, id).await;
}

fn describe(run: &Run) -> String {
    let took = (run.ended_at.unwrap_or(run.started_at) - run.started_at) / 1000;
    let (cost, used) = (run.usage.cost_usd, run.usage);
    let tokens = used.input_tokens + used.output_tokens + used.cache_write_tokens;
    let line = format!(
        "{} {} {took} s ${cost:.3}, {tokens} new and {} cached tokens",
        run.kind, run.exit_status, used.cache_read_tokens
    );
    format!("{line} {}", run.error.as_deref().unwrap_or_default())
}

async fn tasks(app: &App<MockRuntime>, id: &str) -> Vec<Task> {
    let all = state(app).store.list_tasks(id).await;
    all.expect("the tasks are there")
}

async fn report(app: &App<MockRuntime>, project: &Project, branch: &str) {
    for task in tasks(app, &project.id).await {
        println!("\n## {} {}: {}", task.key, task.title, task.status);
        println!(
            "may change {:?}, after {} tasks",
            task.scope_paths,
            task.depends_on.len()
        );
        println!("{}", task.status_reason.as_deref().unwrap_or_default());
        let runs = state(app).store.list_task_runs(&task.id).await;
        for run in runs.expect("the runs are there") {
            println!("- {}", describe(&run));
            for check in run.report.iter().flat_map(|r| &r.checks) {
                println!(
                    "  {} {:?}: {}",
                    check.kind.label(),
                    check.status,
                    check.detail
                );
                // What the reviewer said about each criterion, and the output of what failed.
                let output = check.output.as_deref().unwrap_or_default();
                output.lines().for_each(|line| println!("    {line}"));
            }
        }
    }
    let root = Path::new(&project.root_path);
    let range = format!("main..{branch}");
    println!(
        "\n# Commits\n{}",
        git(root, &["log", "--reverse", "--stat", &range])
    );
    let runs = state(app).store.list_runs(&project.id, 200).await;
    let runs = runs.expect("the runs are there");
    let cost: f64 = runs.iter().map(|r| r.usage.cost_usd).sum();
    println!("\n# {} runs, ${cost:.2}", runs.len());
    println!(
        "Status: {:?}",
        git(root, &["status", "--short", "--branch"])
    );
    println!("Worktrees: {}", git(root, &["worktree", "list"]));
}

/// Every program that works inside this folder. Only Linux can tell.
fn programs(dir: &Path) -> Vec<String> {
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let inside = |p: &std::path::PathBuf| {
        std::fs::read_link(p.join("cwd")).is_ok_and(|cwd| cwd.starts_with(dir))
    };
    let named = |p: std::path::PathBuf| {
        let line = std::fs::read(p.join("cmdline")).unwrap_or_default();
        let line = String::from_utf8_lossy(&line).replace('\0', " ");
        let pid = p.file_name().unwrap_or_default().to_string_lossy();
        format!("{pid} {}", line.chars().take(60).collect::<String>())
    };
    all.map(|e| e.path()).filter(inside).map(named).collect()
}

/// Works on the project in another program, and kills that while task number `at` is worked on.
async fn work_and_kill(app: &App<MockRuntime>, dir: &Path, project: &Project, at: usize) {
    let mut lodestone = Command::new(std::env::current_exe().expect("it has a name"))
        .args(["--exact", "a_lodestone_to_kill", "--nocapture"])
        .env(WORK, format!("{}|{}", dir.display(), project.id))
        .stdin(Stdio::null())
        .spawn()
        .expect("it starts");
    let began = Instant::now();
    loop {
        assert!(began.elapsed() < LIMIT, "task {at} is reached in time");
        tokio::time::sleep(Duration::from_millis(500)).await;
        let all = tasks(app, &project.id).await;
        let done = all.iter().filter(|t| t.status.is_terminal()).count();
        let runs = state(app).store.list_runs(&project.id, 1).await;
        let working = runs.is_ok_and(|r| r[0].ended_at.is_none());
        if done + 1 >= at && all.iter().any(|t| t.status.is_active()) && working {
            break;
        }
    }
    tokio::time::sleep(Duration::from_secs(12)).await;
    let say = |all: Vec<Task>| {
        let all = all.iter().map(|t| format!("{} {}", t.key, t.status));
        all.collect::<Vec<_>>().join(", ")
    };
    println!("\n# Killed after {} s", began.elapsed().as_secs());
    println!("Programs before: {:#?}", programs(dir));
    lodestone.kill().expect("it is killed");
    let _ = lodestone.wait();
    tokio::time::sleep(Duration::from_secs(1)).await;
    println!("Programs 1 s after: {:#?}", programs(dir));
    println!(
        "Tasks as they were left: {}",
        say(tasks(app, &project.id).await)
    );
    let store = &state(app).store;
    recover(store, &Git, dir).await.expect("it recovers");
    let now = store.get_project(&project.id).await.expect("it is there");
    println!(
        "After the next start: {}",
        say(tasks(app, &project.id).await)
    );
    println!("Project: {} {:?}\n", now.status, now.status_reason);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the real claude for many minutes and spends tokens"]
async fn real_claude_finishes_a_plan() {
    let from = std::env::var("LODESTONE_REAL_PROJECT").expect("LODESTONE_REAL_PROJECT is set");
    let request = std::env::var("LODESTONE_REAL_REQUEST").expect("LODESTONE_REAL_REQUEST is set");
    let dir = tempfile::tempdir().expect("a temporary folder").keep();
    println!("Everything is in {}", dir.display());
    let name = Path::new(&from).file_name().expect("a folder");
    let root = dir.join(name);
    let copied = Command::new("cp").arg("-r").arg(&from).arg(&root).status();
    assert!(copied.expect("cp runs").success());
    if !root.join(".git").exists() {
        git(&root, &["init", "--quiet", "--initial-branch=main"]);
        git(&root, &["config", "user.name", "Acme Developer"]);
        git(&root, &["config", "user.email", "dev@acme.example"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "--quiet", "-m", "The project as it is"]);
    }
    let app = open(&dir).await;
    let ws = workspace::workspace_create(state(&app), "Acme".into(), String::new());
    let input = project::CreateProjectInput {
        workspace_id: ws.await.expect("a workspace").id,
        name: String::new(),
        root_path: root.display().to_string(),
        stack_hint: String::new(),
    };
    let made = project::project_create(state(&app), input).await;
    let mut p = made.expect("a project");
    p.settings.concurrency = 2;
    let id = p.id.clone();
    let set = project::project_update_settings(state(&app), id.clone(), p.settings.clone());
    set.await.expect("it is saved");
    let trusted = task::project_trust(state(&app), id.clone()).await;
    trusted.expect("it is saved");

    let began = Instant::now();
    let sized = plan::size_request(&state(&app), &id, &request, |_| {}).await;
    println!("Sized as {}", sized.expect("a size").size);
    let set = plan::plan_set_size(state(&app), id.clone(), JobSize::Medium).await;
    set.expect("it is saved");
    let written = documents::write_roadmap(&state(&app), &id, |_| {}).await;
    written.expect("a roadmap");
    let read = documents::plan_documents(state(&app), id.clone()).await;
    let version = read.expect("a roadmap").roadmap_version;
    let approved =
        approval::plan_approve(state(&app), id.clone(), version.expect("a version"), None);
    approved.await.expect("it is approved");
    println!("Planned in {} s", began.elapsed().as_secs());
    for t in tasks(&app, &id).await {
        println!(
            "{} {} {:?} after {:?}",
            t.key, t.title, t.scope_paths, t.depends_on
        );
    }

    let began = Instant::now();
    if let Ok(at) = std::env::var("LODESTONE_REAL_KILL") {
        let at = at.parse().expect("the number of a task");
        work_and_kill(&app, &dir, &p, at).await;
    }
    work(&app, &id).await;
    let milestones = state(&app).store.list_milestones(&id).await;
    let branch = &milestones.expect("milestones")[0].branch;
    report(&app, &p, branch).await;
    let ended = state(&app).store.get_project(&id).await;
    let ended = ended.expect("the project is there");
    println!(
        "The work took {} s: {} {:?}",
        began.elapsed().as_secs(),
        ended.status,
        ended.status_reason
    );
    assert_eq!(ended.status, ProjectStatus::Completed);
}
