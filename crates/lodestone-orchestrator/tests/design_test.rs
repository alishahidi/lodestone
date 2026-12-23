//! The design review of a task with the tag `ui`. Claude Code is faked, git and the project's commands are real.
#![cfg(unix)]

mod common;

use common::{ends_with, git, review, works, write, Setup, LIMIT};
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_domain::{BudgetScope, RunKind, Task, TaskStatus};
use lodestone_git::{Git, Vcs};
use lodestone_orchestrator::run::TaskLoop;
use lodestone_orchestrator::stop::Stop;
use lodestone_orchestrator::verify::{verify, Before, Work};
use lodestone_planner::run::Planner;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::ClaudeRunner;
use lodestone_store::NewTask;
use serde_json::json;

async fn trusted() -> Setup {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.expect("the test can be set up");
    setup
}

async fn screen(setup: &Setup, tag: &str) -> Task {
    let new = NewTask {
        project_id: setup.project.id.clone(),
        title: "Show the rate".into(),
        tags: vec![tag.into()],
        scope_paths: vec!["invoice.txt".into()],
        acceptance_criteria: vec!["The file names the rate".into()],
        ..Default::default()
    };
    let made = setup.store.create_task(&new).await;
    made.expect("the test can be set up")
}

fn builds(text: impl Into<String>) -> FakeScript {
    let text = text.into();
    works(move |p| write(p, "invoice.txt", &text))
}

/// A reviewer of the design with findings of these weights.
fn designs(weights: &[&str]) -> FakeScript {
    let findings = weights.iter().map(|w| {
        json!({"weight": w, "place": "invoice.txt, the rate", "problem": "It has no label.",
            "fix": "Name it."})
    });
    let answer = json!({"findings": findings.collect::<Vec<_>>()});
    ends_with(json!({"subtype": "success", "is_error": false, "structured_output": answer}))
}

async fn run(setup: &Setup, runner: &FakeRunner, task: &Task) -> Task {
    let all = TaskLoop::new(setup.planner(runner), Git).with_limit(LIMIT);
    let done = all.run(&task.id, &Stop::default(), |_| {}).await;
    done.expect("it ends")
}

/// The design check of the newest attempt.
async fn check(setup: &Setup, task: &Task) -> Option<Check> {
    let runs = setup.store.list_task_runs(&task.id).await;
    let runs = runs.expect("the runs can be read");
    let work = runs.into_iter().find(|r| r.kind == RunKind::Execute)?;
    let mut checks = work.report?.checks.into_iter();
    checks.find(|c| c.kind == CheckKind::Design)
}

#[tokio::test]
async fn a_screen_gets_a_second_review_on_a_strong_model() {
    let setup = trusted().await;
    write(
        setup.root(),
        ".lodestone/docs/RULES.md",
        "Buttons are blue.",
    );
    let task = screen(&setup, "#UI").await;
    let runner = FakeRunner::new([
        builds("total, rate\n"),
        review(true, "Yes."),
        designs(&["could"]),
    ]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    let check = check(&setup, &task).await.unwrap();
    assert_eq!(check.status, CheckStatus::Passed);
    assert!(check.output.unwrap().contains("Could be better"));
    let spec = &runner.specs()[2];
    assert_eq!(spec.model.as_deref(), Some("opus"));
    assert_eq!(spec.tools, ["Read", "Glob", "Grep"]);
    assert_eq!(spec.setting_sources, [""]);
    for part in [
        "Show the rate",
        "Buttons are blue.",
        "- invoice.txt",
        "+total, rate",
    ] {
        assert!(spec.prompt.contains(part), "{part}");
    }
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    assert_eq!(runs[0].kind, RunKind::Review);
}

#[tokio::test]
async fn what_must_be_corrected_goes_back_into_the_task() {
    let setup = trusted().await;
    let task = screen(&setup, "ui").await;
    let runner = FakeRunner::new([
        builds("rate\n"),
        review(true, "Yes."),
        designs(&["must", "could"]),
        builds("rate: 2\n"),
        review(true, "Yes."),
        designs(&[]),
    ]);
    let done = run(&setup, &runner, &task).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 2));
    let again = &runner.specs()[3].prompt;
    assert!(again.contains("Design review: 1 to correct"), "{again}");
    assert!(again.contains("It has no label. Instead: Name it."));
    let shown = git(setup.root(), &["show", "lodestone/tasks:invoice.txt"]);
    assert_eq!(shown, "rate: 2");
}

#[tokio::test]
async fn it_costs_nothing_when_it_is_not_needed() {
    let mut setup = trusted().await;
    // Another tag: nobody asks for a design.
    let task = screen(&setup, "api").await;
    let runner = FakeRunner::new([builds("a\n"), review(true, "Yes.")]);
    assert_eq!(run(&setup, &runner, &task).await.status, TaskStatus::Done);
    assert_eq!(check(&setup, &task).await, None);

    // The acceptance review comes first.
    let task = screen(&setup, "ui").await;
    let no = || [builds("b\n"), review(false, "No.")];
    let max = setup.project.settings.max_attempts as usize;
    let runner = FakeRunner::new((0..max).flat_map(|_| no()));
    let asked = run(&setup, &runner, &task).await;
    assert_eq!(asked.status, TaskStatus::NeedsHuman);
    let waits = check(&setup, &task).await.unwrap();
    assert_eq!(waits.status, CheckStatus::Skipped);

    // The user turned it off, and the report says so.
    let mut settings = setup.project.settings.clone();
    settings.design_review = false;
    let id = setup.project.id.clone();
    let project = setup.store.update_project_settings(&id, &settings).await;
    setup.project = project.unwrap();
    let task = screen(&setup, "ui").await;
    let runner = FakeRunner::new([builds("c\n"), review(true, "Yes.")]);
    assert_eq!(run(&setup, &runner, &task).await.status, TaskStatus::Done);
    let off = check(&setup, &task).await.unwrap();
    assert!(off.status == CheckStatus::Skipped && off.detail.contains("turned off"));
}

#[tokio::test]
async fn work_whose_design_was_not_reviewed_waits_for_it() {
    let setup = trusted().await;
    let task = screen(&setup, "ui").await;
    // The limit of the task is reached with the acceptance review.
    let limit = setup
        .store
        .set_limit(BudgetScope::Task, Some(&setup.project.id), Some(30));
    limit.await.unwrap();
    let runner = FakeRunner::new([builds("rate\n"), review(true, "Yes."), designs(&[])]);
    let waits = run(&setup, &runner, &task).await;
    assert_eq!(waits.status, TaskStatus::NeedsHuman, "{waits:?}");
    assert!(waits.status_reason.unwrap().contains("was not reviewed"));
    let made = check(&setup, &task).await.unwrap();
    assert_eq!(
        (made.status, made.detail.as_str()),
        (CheckStatus::Skipped, "was not made")
    );
    assert_eq!(runner.specs().len(), 2);
}

/// A dev server that says its address the way Vite does, and leaves a file behind.
const SERVER: &str = r#"
const http = require("node:http");
const fs = require("node:fs");
fs.writeFileSync("left-behind.txt", "x");
fs.writeFileSync(process.env.SEEN + "/pid", process.pid + "\n" + process.env.BROWSER);
const page = () => "<!doctype html><title>Acme</title><h1>" + fs.readFileSync("invoice.txt") + "</h1>";
const server = http.createServer((ask, answer) => {
  answer.statusCode = ask.url === "/gone" ? 404 : 200;
  answer.setHeader("content-type", "text/html");
  answer.end(page());
});
server.listen(0, "127.0.0.1", () => console.log("  Local:   http://127.0.0.1:\x1b[1m" + server.address().port + "\x1b[22m/"));
"#;

/// A Playwright that keeps the page's text as the picture.
const PLAYWRIGHT: &str = r#"
exports.chromium = { launch: async () => ({ close: async () => {}, newContext: async (options) => {
  let answer, text;
  return { close: async () => {}, newPage: async () => ({
    on: () => {}, waitForLoadState: async () => {}, evaluate: async () => 9000, url: () => answer.url,
    goto: async (url) => { answer = await fetch(url); text = await answer.text(); return { status: () => answer.status }; },
    screenshot: async ({ clip }) => Buffer.from(options.viewport.width + "x" + clip.height + " " + text),
  }) };
} }) };
"#;

/// A project with a dev server, where the user turned the pictures on.
async fn with_pictures(pages: &[&str], playwright: Option<&str>) -> Setup {
    let mut setup = trusted().await;
    write(setup.root(), "server.cjs", SERVER);
    write(setup.root(), "package.json", "{}");
    write(setup.root(), ".gitignore", "node_modules\n");
    git(setup.root(), &["add", "-A"]);
    git(setup.root(), &["commit", "-qm", "A dev server"]);
    if let Some(code) = playwright {
        write(setup.root(), "node_modules/playwright/index.js", code);
    }
    let mut settings = setup.project.settings.clone();
    settings.design_screenshots = true;
    settings.design_pages = pages.iter().map(|p| (*p).to_owned()).collect();
    let seen = setup.dir.path().display();
    settings.dev_server = Some(format!("SEEN='{seen}' node server.cjs"));
    let id = setup.project.id.clone();
    let project = setup.store.update_project_settings(&id, &settings).await;
    setup.project = project.expect("the test can be set up");
    setup
}

/// Whether the dev server is gone, and what it was told about the browser.
async fn server_is_gone(setup: &Setup) -> bool {
    let seen = std::fs::read_to_string(setup.dir.path().join("pid"));
    let seen = seen.expect("the server started");
    let (pid, browser) = seen.split_once('\n').expect("two lines");
    assert_eq!(browser, "none");
    let status = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    status.is_empty() || status.contains(") Z ")
}

fn reviewed_once() -> FakeRunner {
    FakeRunner::new([builds("rate: 2\n"), review(true, "Yes."), designs(&[])])
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_reviewer_sees_the_screens_with_the_change() {
    let setup = with_pictures(&["/", "/gone"], Some(PLAYWRIGHT)).await;
    let task = screen(&setup, "ui").await;
    let runner = reviewed_once();
    let done = run(&setup, &runner, &task).await;
    assert_eq!(done.status, TaskStatus::Done, "{done:?}");
    let spec = &runner.specs()[2];
    let names: Vec<_> = spec.attachments.iter().map(|a| a.name.as_str()).collect();
    // The dark theme looks the same, so it is there once.
    assert_eq!(
        names,
        [
            "/, wide, 1280 pixels",
            "/, narrow, 390 pixels",
            "/gone, wide, 1280 pixels",
            "/gone, narrow, 390 pixels"
        ]
    );
    let first = String::from_utf8_lossy(&spec.attachments[0].bytes);
    assert!(first.starts_with("1280x2000 "), "{first}");
    assert!(first.contains("rate: 2"), "it is the change: {first}");
    assert!(
        spec.prompt.contains("/gone answered with 404."),
        "{}",
        spec.prompt
    );
    assert!(spec.prompt.contains("only the first 2000 of 9000 pixels"));
    let check = check(&setup, &task).await.unwrap();
    assert!(
        check.detail.contains("Seen in 4 pictures of /, /gone."),
        "{}",
        check.detail
    );
    assert!(server_is_gone(&setup).await);
    // What the server wrote is no part of the work.
    let files = git(setup.root(), &["ls-tree", "--name-only", "lodestone/tasks"]);
    assert!(!files.contains("left-behind"), "{files}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn without_pictures_the_review_is_made_from_the_code_and_says_why() {
    // No Playwright.
    let setup = with_pictures(&[], None).await;
    let why = |setup: Setup| async move {
        let task = screen(&setup, "ui").await;
        let work = builds(format!("rate of {}\n", task.key));
        let runner = FakeRunner::new([work, review(true, "Yes."), designs(&[])]);
        let done = run(&setup, &runner, &task).await;
        assert_eq!(done.status, TaskStatus::Done, "{done:?}");
        assert!(runner.specs()[2].attachments.is_empty());
        assert!(runner.specs()[2]
            .prompt
            .contains("do not claim to have seen"));
        let detail = check(&setup, &task).await.unwrap().detail;
        assert!(detail.contains("without pictures"), "{detail}");
        (detail, setup)
    };
    let (detail, mut setup) = why(setup).await;
    assert!(detail.contains("has no Playwright"), "{detail}");
    assert!(server_is_gone(&setup).await);

    // A server that ends at once, and none at all.
    for (command, expected) in [
        (Some("echo the port is taken; exit 1"), "the port is taken"),
        (None, "no command for the dev server"),
    ] {
        let mut settings = setup.project.settings.clone();
        settings.dev_server = command.map(str::to_owned);
        let id = setup.project.id.clone();
        let project = setup.store.update_project_settings(&id, &settings).await;
        setup.project = project.unwrap();
        let detail;
        (detail, setup) = why(setup).await;
        assert!(detail.contains(expected), "{detail}");
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn no_server_is_started_unless_the_user_turned_it_on() {
    let mut setup = with_pictures(&[], Some(PLAYWRIGHT)).await;
    let mut settings = setup.project.settings.clone();
    settings.design_screenshots = false;
    let id = setup.project.id.clone();
    let project = setup.store.update_project_settings(&id, &settings).await;
    setup.project = project.unwrap();
    let task = screen(&setup, "ui").await;
    let runner = reviewed_once();
    run(&setup, &runner, &task).await;
    assert!(runner.specs()[2].attachments.is_empty());
    assert!(!setup.dir.path().join("pid").exists());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn stopping_the_task_ends_the_server() {
    // A page that never answers.
    let hangs = PLAYWRIGHT.replace(
        "answer = await fetch(url);",
        "await new Promise(() => setInterval(() => {}, 1000));",
    );
    let setup = with_pictures(&[], Some(&hangs)).await;
    let task = screen(&setup, "ui").await;
    let runner = reviewed_once();
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    let stop = Stop::default();
    let asks = async {
        while !setup.dir.path().join("pid").exists() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        stop.ask();
    };
    let (_, ()) = tokio::join!(all.run(&task.id, &stop, |_| {}), asks);
    assert_eq!(runner.specs().len(), 2);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(server_is_gone(&setup).await);
}

/// A server that is not the project's.
const OTHER: &str = r#"
const http = require("node:http");
http.createServer((q, a) => a.end("THE USERS OWN SERVER")).listen(0, "127.0.0.1", function () { require("node:fs").writeFileSync(process.argv[2], String(this.address().port)); });
"#;

/// Another server of the user, which ends with the test.
struct OwnServer(std::process::Child);

impl Drop for OwnServer {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// It is on a port of its own.
fn own_server(setup: &Setup) -> (OwnServer, String) {
    let (js, port) = (
        setup.dir.path().join("own.cjs"),
        setup.dir.path().join("port"),
    );
    std::fs::write(&js, OTHER).expect("the test can be set up");
    let child = std::process::Command::new("node")
        .arg(&js)
        .arg(&port)
        .spawn();
    let server = OwnServer(child.expect("the test can be set up"));
    loop {
        let p = std::fs::read_to_string(&port).unwrap_or_default();
        if !p.is_empty() {
            return (server, p);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

async fn command(setup: &mut Setup, line: String) {
    let mut settings = setup.project.settings.clone();
    settings.dev_server = Some(line);
    let id = setup.project.id.clone();
    setup.project = setup
        .store
        .update_project_settings(&id, &settings)
        .await
        .expect("the test can be set up");
}

async fn photographed(setup: &Setup) -> String {
    let task = screen(setup, "ui").await;
    let runner = reviewed_once();
    run(setup, &runner, &task).await;
    let first = runner.specs()[2]
        .attachments
        .first()
        .map(|a| String::from_utf8_lossy(&a.bytes).into_owned());
    first.unwrap_or_default()
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn vite_whose_port_is_taken() {
    let mut setup = with_pictures(&[], Some(PLAYWRIGHT)).await;
    let (_own, port) = own_server(&setup);
    let seen = setup.dir.path().display().to_string();
    command(&mut setup, format!("echo 'Port {port} is in use, trying another one...'; sleep 0.5; SEEN='{seen}' exec node server.cjs")).await;
    let shown = photographed(&setup).await;
    assert!(shown.contains("rate: 2"), "{shown}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn django_whose_port_is_taken() {
    let mut setup = with_pictures(&[], Some(PLAYWRIGHT)).await;
    let (_own, port) = own_server(&setup);
    // manage.py runserver says its address first, then that the port is taken.
    command(&mut setup, format!("echo 'Starting development server at http://127.0.0.1:{port}/'; sleep 0.3; echo 'Error: That port is already in use.'; exit 1")).await;
    let shown = photographed(&setup).await;
    assert!(!shown.contains("THE USERS OWN SERVER"), "wrong server");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn one_page_that_hangs_costs_not_all_pictures() {
    let hangs = PLAYWRIGHT.replace(
        "evaluate: async () => 9000",
        "evaluate: () => answer.url.endsWith('/hangs') ? new Promise(() => {}) : 900",
    );
    let setup = with_pictures(&["/", "/hangs"], Some(&hangs)).await;
    assert!(photographed(&setup).await.contains("rate: 2"));
}

async fn waits_for_design(setup: &Setup) -> Task {
    let task = screen(setup, "ui").await;
    setup
        .store
        .set_limit(BudgetScope::Task, Some(&setup.project.id), Some(30))
        .await
        .expect("the test can be set up");
    let runner = FakeRunner::new([builds("rate\n"), review(true, "Yes."), designs(&[])]);
    let waits = run(setup, &runner, &task).await;
    assert_eq!(waits.status, TaskStatus::NeedsHuman);
    setup
        .store
        .set_limit(BudgetScope::Task, Some(&setup.project.id), None)
        .await
        .expect("the test can be set up");
    waits
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn mark_done_does_not_commit_what_the_server_wrote() {
    let setup = with_pictures(&[], Some(PLAYWRIGHT)).await;
    let task = waits_for_design(&setup).await;
    let s = lodestone_orchestrator::schedule::Scheduler::new(setup.store.clone());
    s.accept(&Git, setup.dir.path(), &task.id).await.unwrap();
    let files = git(setup.root(), &["ls-tree", "--name-only", "lodestone/tasks"]);
    assert!(!files.contains("left-behind"), "{files}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn try_again_only_reviews() {
    let setup = with_pictures(&[], Some(PLAYWRIGHT)).await;
    let task = waits_for_design(&setup).await;
    let runner = FakeRunner::new([review(true, "Yes."), designs(&[])]);
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    let done = all.run(&task.id, &Stop::default(), |_| {}).await;
    let done = done.unwrap();
    assert_eq!(done.status, TaskStatus::Done, "{:?}", done.status_reason);
    assert_eq!(runner.specs().len(), 2, "the work itself was paid for");
}

/// The same with a file that the project's own test command wrote.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn mark_done_does_not_commit_what_a_test_command_wrote() {
    let mut setup = trusted().await;
    let mut settings = setup.project.settings.clone();
    settings.verify.test = Some("echo x > left-behind.txt".into());
    let id = setup.project.id.clone();
    setup.project = setup
        .store
        .update_project_settings(&id, &settings)
        .await
        .unwrap();
    let task = screen(&setup, "api").await;
    setup
        .store
        .set_limit(BudgetScope::Task, Some(&id), Some(15))
        .await
        .unwrap();
    let runner = FakeRunner::new([builds("rate\n"), review(true, "Yes.")]);
    let waits = run(&setup, &runner, &task).await;
    assert_eq!(waits.status, TaskStatus::NeedsHuman, "{waits:?}");
    let s = lodestone_orchestrator::schedule::Scheduler::new(setup.store.clone());
    s.accept(&Git, setup.dir.path(), &task.id).await.unwrap();
    let files = git(setup.root(), &["ls-tree", "--name-only", "lodestone/tasks"]);
    assert!(!files.contains("left-behind"), "{files}");
}

/// With the Playwright and the Chromium of this repository. `cargo test ... -- --ignored`.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "needs the browser of the UI tests"]
async fn the_real_playwright_takes_the_pictures() {
    let setup = with_pictures(&["/"], None).await;
    let own = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/ui/node_modules/@playwright"
    );
    std::fs::create_dir_all(setup.root().join("node_modules")).unwrap();
    std::os::unix::fs::symlink(own, setup.root().join("node_modules/@playwright")).unwrap();
    let task = screen(&setup, "ui").await;
    let runner = reviewed_once();
    run(&setup, &runner, &task).await;
    let pictures = &runner.specs()[2].attachments;
    let detail = check(&setup, &task).await.unwrap().detail;
    assert_eq!(pictures.len(), 2, "{detail}");
    // JPEG files.
    assert!(pictures
        .iter()
        .all(|p| p.bytes.starts_with(&[0xff, 0xd8, 0xff])));
    assert!(server_is_gone(&setup).await);
}

/// Work that does what was asked and that nobody would want to use, in front of the real reviewers. Spends tokens:
/// `cargo test -p lodestone-orchestrator --test design_test -- --ignored --nocapture real_claude`.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "runs the real Claude Code, and needs the browser of the UI tests"]
async fn real_claude_sees_what_is_wrong_with_a_screen() {
    let setup = with_pictures(&["/"], None).await;
    let own = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/ui/node_modules/@playwright"
    );
    std::fs::create_dir_all(setup.root().join("node_modules")).unwrap();
    std::os::unix::fs::symlink(own, setup.root().join("node_modules/@playwright")).unwrap();
    let new = NewTask {
        project_id: setup.project.id.clone(),
        title: "Delete an invoice".into(),
        description: "Each invoice in the list can be deleted.".into(),
        tags: vec!["ui".into()],
        scope_paths: vec!["invoice.txt".into()],
        acceptance_criteria: vec!["A click on the bin removes the line".into()],
        ..Default::default()
    };
    let task = setup.store.create_task(&new).await.unwrap();
    let head = git(setup.root(), &["rev-parse", "HEAD"]);
    let path = setup.worktree();
    let tree = Git.add_worktree(setup.root(), &path, &head).await.unwrap();
    let before = Before::look(&setup.project, &path, false, Vec::new(), LIMIT).await;
    // The dev server shows this file as the body of the page. The bin has no name, no keyboard and hardly any contrast.
    let page = "<ul style=\"list-style:none\">\n<li>2026-041, Ada GmbH <span onclick=\"this.parentNode.remove()\" \
        style=\"color:#e8e8e8;cursor:pointer;font-size:9px\">&#128465;&#65038;</span></li>\n<li>2026-042, Grace BV <span \
        onclick=\"this.parentNode.remove()\" style=\"color:#e8e8e8;cursor:pointer;font-size:9px\">&#128465;&#65038;</span></li>\n</ul>\n";
    write(&path, "invoice.txt", page);
    let changes = Git.collect(&tree).await.unwrap();
    let patch = Git.diff(&tree).await.unwrap();
    let work = Work {
        project: &setup.project,
        task: &task,
        tree: &tree,
        changes: &changes,
        patch: &patch,
        links: "",
        messages: "",
        rules: "Everything works with the keyboard alone.",
    };
    let claude = ClaudeRunner::new("claude");
    let planner = Planner::new(claude, setup.store.clone(), setup.dir.path());
    let report = verify(&planner, work, &before, LIMIT, &Stop::default(), |_| {}).await;
    let report = report.unwrap();
    for check in &report.checks {
        let output = check.output.as_deref().unwrap_or_default();
        println!(
            "{:?} {:?}: {}\n{output}",
            check.kind, check.status, check.detail
        );
    }
    for run in setup.store.list_task_runs(&task.id).await.unwrap() {
        println!("{} with {}: {:?}", run.kind, run.model, run.usage);
    }
    let design = report.checks.last().unwrap();
    assert_eq!(
        (design.kind, design.status),
        (CheckKind::Design, CheckStatus::Failed)
    );
    assert!(design.detail.contains("Seen in"), "{}", design.detail);
}
