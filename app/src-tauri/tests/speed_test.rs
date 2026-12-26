//! How long the screens wait for their data when there is much of it. Only measures:
//! `cargo test -p lodestone-app --test speed_test --release -- --ignored --nocapture`.

use std::future::Future;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use lodestone_app_lib::commands::{
    budget, detect, library, links, project, report, task, workspace,
};
use lodestone_app_lib::state::AppState;
use lodestone_domain::scope::Scope;
use lodestone_domain::{RunExitStatus, RunKind, TaskStatus, Usage};
use lodestone_git::{Git, Vcs};
use lodestone_orchestrator::context::look_at_files;
use lodestone_store::{NewRun, NewTask, Store};
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Manager, State};

const PROJECTS: usize = 60;
const TASKS: usize = 200;
/// What a person feels as "at once" is a tenth of a second. A slower computer than this one gets five times that.
const LIMIT: Duration = Duration::from_millis(500);

struct Busy {
    app: App<MockRuntime>,
    dir: tempfile::TempDir,
    workspace: String,
    projects: Vec<String>,
    runs: Vec<String>,
    slow: std::sync::Mutex<Vec<String>>,
}

impl Busy {
    async fn new() -> Self {
        let dir = tempfile::tempdir().expect("it can be measured");
        let store = Store::open(&dir.path().join("test.db"))
            .await
            .expect("it can be measured");
        let app = mock_app();
        app.manage(AppState::new(store, dir.path().to_path_buf()));
        let mut busy = Self {
            app,
            dir,
            workspace: String::new(),
            projects: Vec::new(),
            runs: Vec::new(),
            slow: std::sync::Mutex::default(),
        };
        let made = workspace::workspace_create(busy.state(), "Acme".into(), String::new());
        busy.workspace = made.await.expect("it can be measured").id;
        for n in 0..PROJECTS {
            busy.fill(n).await;
        }
        busy
    }

    fn state(&self) -> State<'_, AppState> {
        self.app.state()
    }

    async fn fill(&mut self, n: usize) {
        let folder = self.dir.path().join(format!("service-{n}"));
        std::fs::create_dir(&folder).expect("it can be measured");
        std::fs::write(
            folder.join("package.json"),
            format!(r#"{{"name":"service-{n}"}}"#),
        )
        .expect("it can be measured");
        let input = project::CreateProjectInput {
            workspace_id: self.workspace.clone(),
            name: format!("service-{n}"),
            root_path: folder.display().to_string(),
            stack_hint: String::new(),
        };
        let project = project::project_create(self.state(), input)
            .await
            .expect("it can be measured")
            .id;
        for t in 0..TASKS {
            let run = self.one_task(&project, t).await;
            self.runs.push(run);
        }
        self.projects.push(project);
    }

    async fn one_task(&self, project: &str, n: usize) -> String {
        let store = self.state().store.clone();
        let new = NewTask {
            project_id: project.into(),
            title: format!("Change number {n}"),
            description: "Some words about it. ".repeat(20),
            token_estimate: 1000,
            ..Default::default()
        };
        let task = store.create_task(&new).await.expect("it can be measured");
        let new = NewRun {
            project_id: project.into(),
            task_id: Some(task.id.clone()),
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = store.create_run(&new).await.expect("it can be measured");
        let usage = Usage {
            input_tokens: 1000,
            output_tokens: 200,
            ..Usage::default()
        };
        store
            .set_run_usage(&run.id, &usage)
            .await
            .expect("it can be measured");
        store
            .finish_run(&run.id, RunExitStatus::Success, None)
            .await
            .expect("it can be measured");
        for status in [
            TaskStatus::Ready,
            TaskStatus::InProgress,
            TaskStatus::Verifying,
            TaskStatus::Done,
        ] {
            // A few wait for a person, two in each project.
            let to = if status == TaskStatus::Done && n.is_multiple_of(100) {
                TaskStatus::NeedsHuman
            } else {
                status
            };
            store
                .set_task_status(&task.id, to, None)
                .await
                .expect("it can be measured");
        }
        let commit = "a".repeat(40);
        store
            .set_task_result(&task.id, Some("Done."), Some(&commit))
            .await
            .expect("it can be measured");
        run.id
    }

    async fn time<T>(&self, what: &str, work: impl Future<Output = T>) -> T {
        let began = Instant::now();
        let result = work.await;
        let took = began.elapsed();
        println!("{what}: {took:?}");
        if took > LIMIT {
            self.slow
                .lock()
                .expect("it can be measured")
                .push(format!("{what}: {took:?}"));
        }
        result
    }
}

#[tokio::test]
#[ignore = "only measures"]
async fn how_long_screens_wait_for_many_tasks() {
    let began = Instant::now();
    let t = Busy::new().await;
    println!("(made {} tasks in {:?})", PROJECTS * TASKS, began.elapsed());
    let ws = || t.workspace.clone();
    let one = || t.projects[0].clone();
    t.time("project_list", project::project_list(t.state(), ws()))
        .await
        .expect("it can be measured");
    t.time("work_now", task::work_now(t.state(), ws()))
        .await
        .expect("it can be measured");
    t.time("work_all", task::work_all(t.state()))
        .await
        .expect("it can be measured");
    t.time("task_board", task::task_board(t.state(), one()))
        .await
        .expect("it can be measured");
    t.time("task_times", task::task_times(t.state(), one()))
        .await
        .expect("it can be measured");
    t.time(
        "task_critical_path",
        task::task_critical_path(t.state(), one()),
    )
    .await
    .expect("it can be measured");
    t.time(
        "activity_list",
        project::activity_list(t.state(), None, 500),
    )
    .await
    .expect("it can be measured");
    t.time("budget_today", budget::budget_today(t.state()))
        .await
        .expect("it can be measured");
    t.time(
        "budget_workspace",
        budget::budget_workspace(t.state(), ws()),
    )
    .await
    .expect("it can be measured");
    t.time("budget_project", budget::budget_project(t.state(), one()))
        .await
        .expect("it can be measured");
    let all = report::report_get(t.state(), ws(), None, 0, i64::MAX);
    t.time("report of everything", all)
        .await
        .expect("it can be measured");
    t.time(
        "library_projects",
        library::library_projects(t.state(), ws()),
    )
    .await
    .expect("it can be measured");
    t.time("link_detect", links::link_detect(t.state(), ws()))
        .await
        .expect("it can be measured");
    let words = "merge staging into this and create a document";
    t.time(
        "request_detect",
        detect::request_detect(t.state(), ws(), Some(one()), words.into()),
    )
    .await
    .expect("it can be measured");
    let slow = t.slow.lock().expect("it can be measured").clone();
    assert!(slow.is_empty(), "slower than {LIMIT:?}: {slow:#?}");
}

fn git(folder: &Path, args: &[&str]) {
    let who = ["-c", "user.name=A", "-c", "user.email=a@acme.example"];
    let ended = Command::new("git")
        .args(who)
        .args(args)
        .current_dir(folder)
        .status();
    assert!(ended.expect("it can be measured").success());
}

#[tokio::test]
#[ignore = "only measures"]
async fn how_long_a_large_repository_takes() {
    let dir = tempfile::tempdir().expect("it can be measured");
    let root = dir.path().join("large");
    for n in 0..20_000 {
        let folder = root.join(format!("src/p{}/q{}", n % 100, n % 7));
        std::fs::create_dir_all(&folder).expect("it can be measured");
        let text =
            format!("export function f{n}(a: number) {{\n  return a + {n};\n}}\n").repeat(30);
        std::fs::write(folder.join(format!("f{n}.ts")), text).expect("it can be measured");
    }
    git(&root, &["init", "--quiet"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "x"]);
    let scope = Scope::new(&["src/p1/**".into()]).expect("it can be measured");
    for round in ["first", "second"] {
        let began = Instant::now();
        let files = look_at_files(&Git, &root, "HEAD", &[], &scope)
            .await
            .expect("it can be measured");
        println!("files looked at, {round}: {:?}", began.elapsed());
        let map = files.map(2_000);
        println!(
            "map of {} of {} files, {round}: {:?}",
            map.files,
            files.all,
            began.elapsed()
        );
    }
    let place = dir.path().join("tree");
    let began = Instant::now();
    Git.add_worktree(&root, &place, "HEAD")
        .await
        .expect("it can be measured");
    println!("worktree: {:?}", began.elapsed());
}

#[tokio::test]
#[ignore = "only measures"]
async fn how_long_a_long_log_takes() {
    let dir = tempfile::tempdir().expect("it can be measured");
    let path = dir.path().join("run.jsonl");
    let line = serde_json::json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "A step was done. ".repeat(12)}]}});
    std::fs::write(&path, format!("{line}\n").repeat(400_000)).expect("it can be measured");
    println!(
        "{} MB",
        std::fs::metadata(&path).expect("it can be measured").len() / 1_000_000
    );
    let began = Instant::now();
    let page = lodestone_runner::read_log(&path, None)
        .await
        .expect("it can be measured");
    println!(
        "the end of it, {} lines: {:?}",
        page.lines.len(),
        began.elapsed()
    );
    let began = Instant::now();
    let (mut from, mut lines) = (0, 0);
    loop {
        let page = lodestone_runner::read_log(&path, Some(from))
            .await
            .expect("it can be measured");
        (from, lines) = (page.next, lines + page.lines.len());
        if !page.more {
            break;
        }
    }
    println!("all of it, {lines} lines: {:?}", began.elapsed());
}
