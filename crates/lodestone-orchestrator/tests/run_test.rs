//! One task from ready to a commit, and every way it can go wrong. Claude Code is faked, git and
//! the project's commands are real.
#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{changed, ends_with, git, read, review, works, write, Setup, LIMIT};
use lodestone_domain::verify::{CheckKind, CheckStatus};
use lodestone_domain::{
    ItemBody, McpServer, ProjectSettings, RunExitStatus, RunKind, Task, TaskStatus,
};
use lodestone_git::Git;
use lodestone_guard::{Rules, Unsure};
use lodestone_orchestrator::guard::{rules_beside, Programs};
use lodestone_orchestrator::run::{TaskError, TaskEvent, TaskLoop, TaskStep};
use lodestone_orchestrator::stop::Stop;
use lodestone_planner::run::PlanningEvent;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::{event_kinds, ItemDraft, NewEvent, NewTask, TaskPatch};
use serde_json::{json, Value};

fn names_the_rate() -> FakeScript {
    works(|p| write(p, "invoice.txt", "total, rate\n"))
}

async fn trusted() -> Setup {
    let setup = Setup::new().await;
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.expect("the test can be set up");
    setup
}

async fn run_with(
    setup: &Setup,
    runner: &FakeRunner,
    task: &Task,
    stop: &Stop,
    on_event: impl FnMut(TaskEvent) + Send,
) -> Result<Task, TaskError> {
    let all = TaskLoop::new(setup.planner(runner), Git).with_limit(LIMIT);
    all.run(&task.id, stop, on_event).await
}

async fn run(setup: &Setup, runner: &FakeRunner, task: &Task) -> Result<Task, TaskError> {
    run_with(setup, runner, task, &Stop::default(), |_| {}).await
}

async fn now(setup: &Setup, task: &Task) -> Task {
    let task = setup.store.get_task(&task.id).await;
    task.expect("the task is there")
}

/// The files that came into the user's folder.
fn landed(setup: &Setup) -> String {
    changed(setup.root())
}

#[tokio::test]
async fn checked_work_comes_into_the_folder_and_is_kept_as_one_commit() {
    let setup = trusted().await;
    let task = setup.task().await;
    let main = git(setup.root(), &["rev-parse", "main"]);
    write(setup.root(), "notes.txt", "the person's own");
    let runner = FakeRunner::new([names_the_rate(), review(true, "invoice.txt names it.")]);
    let steps = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&steps);
    let done = run_with(&setup, &runner, &task, &Stop::default(), move |event| {
        if let TaskEvent::Step(step, attempt) = event {
            seen.lock().unwrap().push((step, attempt));
        }
    })
    .await
    .unwrap();

    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    assert_eq!(done.summary.as_deref(), Some("Added the rate."));
    let commit = done.commit_sha.unwrap();
    let message = git(setup.root(), &["log", "-1", "--format=%B", &commit]);
    let key = &task.key;
    let expected = format!("[lodestone] Add a rate\n\nAdded the rate.\n\nTask: {key}");
    assert_eq!(message, expected);
    let args = ["show", "--format=", "--name-only", &commit];
    assert_eq!(git(setup.root(), &args), "invoice.txt");
    // Nothing is committed for the person, their own file is as it was, and nothing is left behind.
    assert_eq!(git(setup.root(), &["rev-parse", "main"]), main);
    let status = git(setup.root(), &["status", "--short"]);
    assert_eq!(status, "M invoice.txt\n?? notes.txt");
    assert_eq!(git(setup.root(), &["worktree", "list"]).lines().count(), 1);

    use TaskStep::*;
    let steps = steps.lock().unwrap().clone();
    assert_eq!(steps, [(Preparing, 1), (Working, 1), (Checking, 1)]);
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    let work = runs.iter().find(|r| r.kind == RunKind::Execute).unwrap();
    assert_eq!(work.exit_status, RunExitStatus::Success);
    assert!(work.report.as_ref().unwrap().passed());
}

#[tokio::test]
async fn the_session_may_change_only_its_folder_and_push_nothing() {
    let setup = trusted().await;
    let task = setup.task().await;
    let runner = FakeRunner::new([names_the_rate(), review(true, "Yes.")]);
    run(&setup, &runner, &task).await.unwrap();
    let spec = &runner.specs()[0];
    assert_ne!(spec.cwd, setup.root());
    assert!(spec.tools.contains(&"Edit".to_owned()));
    // Allowed by the mode, and only inside the folder.
    assert!(!spec.allowed_tools.contains(&"Edit".to_owned()));
    assert!(spec.allowed_tools.contains(&"Bash".to_owned()));
    assert!(spec
        .disallowed_tools
        .contains(&"Bash(git push:*)".to_owned()));
    for part in [
        "Add a rate",
        "1. The file names the rate",
        "- src/**",
        "`sh check.sh`",
    ] {
        assert!(spec.prompt.contains(part), "{part}");
    }

    // A push from a script fails too, before anything leaves the computer.
    let mut command = std::process::Command::new("git");
    command
        .args(["push", "https://git.acme.example/billing.git", "main"])
        .current_dir(setup.root())
        .envs(spec.env.iter().map(|(k, v)| (k, v)));
    let output = command.output().unwrap();
    assert!(!output.status.success());
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(said.contains("lodestone-does-not-push"), "{said}");
}

fn programs(setup: &Setup) -> Programs {
    write(setup.dir.path(), "bin/lodestone-hook", "");
    write(setup.dir.path(), "bin/lodestone-mcp-server", "");
    Programs::in_folder(&setup.dir.path().join("bin")).expect("the test can be set up")
}

/// Reports a blocker as soon as a session runs: its tools write to the same database.
async fn says_blocker(setup: &Setup, task: &Task) {
    loop {
        let runs = setup.store.list_task_runs(&task.id).await;
        if let Some(run) = runs.expect("the runs can be read").first() {
            let payload = json!({"run_id": run.id, "what": "rates.txt is missing"});
            let (project, id) = (Some(task.project_id.as_str()), Some(task.id.as_str()));
            let event = NewEvent::new(event_kinds::BLOCKER_REPORTED, project, id, payload);
            let kept = setup.store.append_event(&event).await;
            return kept.expect("it can be reported");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn a_session_that_reports_a_blocker_leaves_the_task_to_a_person() {
    let setup = trusted().await;
    let task = setup.task().await;
    let session = works(|p| write(p, "invoice.txt", "half done\n"));
    let session = session.with_delay(Duration::from_millis(300));
    let runner = FakeRunner::new([session, names_the_rate(), review(true, "Yes.")]);
    let says = says_blocker(&setup, &task);
    let (stuck, ()) = tokio::join!(run(&setup, &runner, &task), says);
    let stuck = stuck.unwrap();
    assert_eq!(stuck.status, TaskStatus::NeedsHuman);
    let reason = stuck.status_reason.unwrap();
    assert_eq!(reason, "Claude Code cannot go on: rates.txt is missing");
    // Nothing was reviewed, and what an earlier session said does not stop the next one.
    assert_eq!(runner.specs().len(), 1);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
}

/// What Claude Code does with these settings is checked in `lodestone-hook`.
#[tokio::test]
async fn a_session_is_watched_with_the_rules_of_its_task() {
    let setup = trusted().await;
    let task = setup.task().await;
    let programs = programs(&setup);
    let seen = Arc::new(Mutex::new(None));
    let keep = Arc::clone(&seen);
    let session = works(|p| write(p, "invoice.txt", "total, rate\n"));
    let change = session.on_start.clone().unwrap();
    let session = session.on_start(move |spec| {
        change(spec);
        let settings: Value = serde_json::from_str(spec.settings.as_ref().unwrap()).unwrap();
        let hook = &settings["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!(hook["onFailure"], "block");
        assert_eq!(settings["disableAllHooks"], false);
        let file = PathBuf::from(hook["args"][0].as_str().unwrap());
        let tools = std::fs::read_to_string(spec.mcp_config.as_ref().unwrap()).unwrap();
        assert!(tools.contains("lodestone-mcp-server") && tools.contains("lodestone.db"));
        assert!(spec.allowed_tools.contains(&"mcp__lodestone".to_owned()));
        let asked = spec.permission_tool.as_deref();
        assert_eq!(asked, Some("mcp__lodestone__permission"));
        *keep.lock().unwrap() = Some((Rules::load(&file).unwrap(), file, spec.cwd.clone()));
    });
    let runner = FakeRunner::new([session, review(true, "Yes.")]);
    let all = TaskLoop::new(setup.planner(&runner), Git).guarded(programs);
    let done = all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    let (rules, file, folder) = seen.lock().unwrap().take().unwrap();
    assert_eq!(rules.scope, task.scope_paths);
    // The folder is gone by now, so only its end can be compared.
    assert_eq!(rules.folder.file_name(), folder.file_name());
    assert_eq!(rules.unsure, Unsure::Ask);
    assert_eq!(rules.own, setup.root().canonicalize().unwrap());
    assert!(!file.exists());
    // The review only reads, and needs no guard.
    assert_eq!(runner.specs()[1].settings, None);

    let missing = Programs::in_folder(setup.dir.path()).unwrap_err();
    assert!(missing.contains("lodestone-hook"), "{missing}");
}

#[tokio::test]
async fn a_session_gets_the_servers_of_the_library_that_its_project_uses() {
    let setup = trusted().await;
    let task = setup.task().await;
    let server = |name: &str, used_by| ItemDraft {
        name: name.into(),
        used_by,
        body: ItemBody::McpServer {
            server: McpServer::Http {
                url: format!("https://{name}.acme.test"),
                headers: [("Authorization".into(), "Bearer ${TICKETS}".into())].into(),
            },
        },
    };
    let project = setup.store.get_project(&task.project_id).await.unwrap();
    // The last one would be asked in Lodestone's place.
    for (name, used_by) in [
        ("tickets", None),
        ("other", Some(vec![])),
        ("lodestone", None),
    ] {
        let made = setup
            .store
            .create_library_item(&project.workspace_id, server(name, used_by));
        made.await.unwrap();
    }
    let seen = Arc::new(Mutex::new(Value::Null));
    let keep = Arc::clone(&seen);
    let session = works(|p| write(p, "invoice.txt", "total, rate\n"));
    let change = session.on_start.clone().unwrap();
    let session = session.on_start(move |spec| {
        change(spec);
        let tools = std::fs::read_to_string(spec.mcp_config.as_ref().unwrap()).unwrap();
        *keep.lock().unwrap() = serde_json::from_str(&tools).unwrap();
        // The user is asked before one of their tools runs.
        assert!(!spec.allowed_tools.iter().any(|t| t.contains("tickets")));
    });
    let runner = FakeRunner::new([session, review(true, "Yes.")]);
    let all = TaskLoop::new(setup.planner(&runner), Git).guarded(programs(&setup));
    all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    let servers = seen.lock().unwrap()["mcpServers"].take();
    assert_eq!(servers.as_object().unwrap().len(), 2, "{servers}");
    assert_eq!(
        servers["tickets"]["headers"]["Authorization"],
        "Bearer ${TICKETS}"
    );
    assert_eq!(servers["lodestone"]["type"], "stdio");
}

#[tokio::test]
async fn a_task_gets_the_library_only_while_it_works_and_the_project_no_file() {
    let setup = trusted().await;
    let task = setup.task().await;
    let patch = TaskPatch {
        tags: Some(vec!["db".into()]),
        ..TaskPatch::default()
    };
    let task = setup.store.update_task(&task.id, &patch).await.unwrap();
    let project = setup.store.get_project(&task.project_id).await.unwrap();
    for (name, tag) in [("migrations", "db"), ("screens", "ui")] {
        let body = ItemBody::Skill {
            description: format!("For {tag}"),
            tags: vec![tag.into()],
            text: "Go.".into(),
            files: vec![],
        };
        let (name, used_by) = (name.into(), None);
        let draft = ItemDraft {
            name,
            used_by,
            body,
        };
        let made = setup
            .store
            .create_library_item(&project.workspace_id, draft);
        made.await.unwrap();
    }
    for (name, paths) in [("always", vec![]), ("invoices", vec!["*.txt".to_owned()])] {
        let body = ItemBody::Rule {
            paths,
            priority: 50,
            text: format!("Text of {name}."),
        };
        let draft = ItemDraft {
            name: name.into(),
            used_by: None,
            body,
        };
        let made = setup
            .store
            .create_library_item(&project.workspace_id, draft);
        made.await.unwrap();
    }
    let seen = Arc::new(Mutex::new(Vec::new()));
    let session = |text: &'static str| {
        let keep = Arc::clone(&seen);
        let session = works(move |p| write(p, "invoice.txt", text));
        let change = session.on_start.clone().unwrap();
        session.on_start(move |spec| {
            change(spec);
            let folder = spec.plugin.clone().unwrap();
            assert!(folder.join("skills/migrations/SKILL.md").is_file());
            assert!(!folder.join("skills/screens").exists());
            assert!(spec.tools.contains(&"Skill".to_owned()));
            let told = std::fs::read_to_string(spec.append_system_prompt_file.as_ref().unwrap());
            let told = told.unwrap();
            assert!(told.contains("Text of always.") && !told.contains("Text of invoices."));
            let rules = Rules::load(&rules_beside(spec.log_path.as_ref().unwrap())).unwrap();
            assert_eq!(rules.path_rules[0].text.trim(), "Text of invoices.");
            assert!(rules.path_rules.len() == 1 && rules.told.is_some());
            assert!(!spec.cwd.join(".claude").exists());
            keep.lock().unwrap().push(folder);
        })
    };
    // Twice, because a session that goes on must find its skills where they were.
    let (first, second) = (session("total, half\n"), session("total, rate\n"));
    let runner = FakeRunner::new([first, review(false, "No."), second, review(true, "Yes.")]);
    let all = TaskLoop::new(setup.planner(&runner), Git).guarded(programs(&setup));
    all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    let folders = seen.lock().unwrap().clone();
    assert_eq!((folders.len(), &folders[0]), (2, &folders[1]));
    assert!(!folders[0].exists());
}

/// A session that uses `n` tools, none of which changes a file of the task, and then ends.
fn wanders(n: usize) -> FakeScript {
    let mut lines = Vec::new();
    for i in 0..n {
        let id = format!("t{i}");
        let input = json!({"command": format!("ls games/{i}")});
        let call = json!({"type": "tool_use", "id": id, "name": "Bash", "input": input});
        lines.push(json!({"type": "assistant", "message": {"id": id, "content": [call]}}));
        let result = json!({"type": "tool_result", "tool_use_id": id, "content": "x"});
        lines.push(json!({"type": "user", "message": {"content": [result]}}));
    }
    let mut script = names_the_rate();
    let lines = lines.iter().map(Value::to_string);
    script.lines = lines.chain(script.lines).collect();
    script.with_delay(Duration::from_millis(40))
}

/// Answers each run by what it is asked. The sessions come from `sessions`, in order.
fn watched(sessions: Vec<FakeScript>, on_task: bool) -> FakeRunner {
    let sessions = Mutex::new(sessions.into_iter());
    FakeRunner::answering(move |spec| {
        if spec.prompt.contains("still works on this task") {
            let answer = json!({"on_task": on_task, "reason": "It looks at games."});
            return ends_with(
                json!({"subtype": "success", "is_error": false, "structured_output": answer}),
            );
        }
        if spec.json_schema.is_some() {
            return review(true, "Yes.");
        }
        let mut sessions = sessions.lock().expect("one at a time");
        sessions
            .next()
            .expect("there is a session for each attempt")
    })
}

async fn run_watched(setup: &Setup, runner: &FakeRunner, task: &Task) -> Task {
    let settings = ProjectSettings {
        drift_check_every: 3,
        ..setup.project.settings.clone()
    };
    let id = &setup.project.id;
    setup
        .store
        .update_project_settings(id, &settings)
        .await
        .expect("the test can be set up");
    let all = TaskLoop::new(setup.planner(runner), Git).guarded(programs(setup));
    let stop = Stop::default();
    let ended = all.run(&task.id, &stop, |_| {});
    let ended = tokio::time::timeout(Duration::from_secs(30), ended).await;
    ended.expect("it ends").expect("the task is worked on")
}

#[tokio::test]
async fn a_session_that_leaves_its_task_is_told_once_and_then_stopped() {
    let setup = trusted().await;
    let task = setup.task().await;
    let heard = Arc::new(Mutex::new(String::new()));
    let keep = Arc::clone(&heard);
    let lost = wanders(30).on_start(move |spec| {
        let log = spec.log_path.clone().unwrap();
        let keep = Arc::clone(&keep);
        // As the hook does: it takes the message away.
        std::thread::spawn(move || {
            for _ in 0..500 {
                let file = log.with_extension("advice.txt");
                if let Ok(text) = std::fs::read_to_string(&file) {
                    std::fs::remove_file(&file).unwrap();
                    *keep.lock().unwrap() = text;
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
    });
    let runner = watched(vec![lost, names_the_rate()], false);
    let done = run_watched(&setup, &runner, &task).await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.attempts, 2);
    let said = heard.lock().unwrap().clone();
    assert!(said.contains("It looks at games."), "{said}");

    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    let of = |kind| runs.iter().filter(move |r| r.kind == kind);
    assert_eq!(of(RunKind::Watch).count(), 2);
    let first = of(RunKind::Execute).next_back().unwrap();
    assert_eq!(first.exit_status, RunExitStatus::Drifted);
    // The next attempt knows why.
    let next = runner
        .specs()
        .into_iter()
        .rfind(|s| s.json_schema.is_none());
    let next = next.unwrap().prompt;
    assert!(next.contains("left its task. It looks at games."), "{next}");
    let events = setup.store.list_task_events(&task.id).await.unwrap();
    let drifted = events.iter().filter(|e| e.kind == event_kinds::RUN_DRIFTED);
    let stopped: Vec<_> = drifted.map(|e| e.payload["stopped"].clone()).collect();
    assert_eq!(stopped, [false, true]);
}

#[tokio::test]
async fn a_session_is_not_stopped_before_it_was_told() {
    let setup = trusted().await;
    let task = setup.task().await;
    // Nothing takes the message away, as when each of its tools fails.
    let runner = watched(vec![wanders(30)], false);
    let done = run_watched(&setup, &runner, &task).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    let events = setup.store.list_task_events(&task.id).await.unwrap();
    let drifted = events.iter().filter(|e| e.kind == event_kinds::RUN_DRIFTED);
    assert_eq!(drifted.count(), 1);
}

#[tokio::test]
async fn a_blocker_counts_also_when_the_session_ran_out_of_turns() {
    let setup = trusted().await;
    let task = setup.task().await;
    let out = json!({"subtype": "error_max_turns", "is_error": true});
    let out = ends_with(out).with_delay(Duration::from_millis(300));
    let runner = FakeRunner::new([out, names_the_rate(), review(true, "Yes.")]);
    let says = says_blocker(&setup, &task);
    let (ended, ()) = tokio::join!(run(&setup, &runner, &task), says);
    let ended = ended.unwrap();
    assert_eq!(ended.status, TaskStatus::NeedsHuman);
    assert!(ended
        .status_reason
        .unwrap()
        .contains("rates.txt is missing"));
    assert_eq!(runner.specs().len(), 1);
}

#[tokio::test]
async fn a_session_that_only_reads_for_its_task_goes_on() {
    let setup = trusted().await;
    let task = setup.task().await;
    let runner = watched(vec![wanders(10)], true);
    let done = run_watched(&setup, &runner, &task).await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    // None is left open, also not one that was asked just before the end.
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    assert!(runs.iter().any(|r| r.kind == RunKind::Watch));
    assert!(runs.iter().all(|r| r.exit_status != RunExitStatus::Running));
}

#[tokio::test]
async fn a_refused_attempt_is_corrected_with_the_verifiers_output() {
    let setup = trusted().await;
    let task = setup.task().await;
    let runner = FakeRunner::new([
        works(|p| {
            write(p, "invoice.txt", "total, rate\n");
            write(p, "broken", "x");
        }),
        works(|p| {
            // The first attempt's work is still there.
            assert!(
                std::fs::read_to_string(p.join("invoice.txt")).is_ok_and(|t| t.contains("rate"))
            );
            std::fs::remove_file(p.join("broken")).unwrap();
        }),
        review(true, "Yes."),
    ]);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 2));
    assert_eq!(done.status_reason, None);
    let second = &runner.specs()[1].prompt;
    assert!(second.contains("broken is there") && second.contains("broken is outside"));
    assert!(second.contains("Add a rate"), "the task is said again");
    assert_eq!(landed(&setup), "invoice.txt");
}

#[tokio::test]
async fn after_the_last_attempt_the_task_needs_a_person() {
    let setup = trusted().await;
    let task = setup.task().await;
    let bad = || works(|p| write(p, "invoice.txt", "total!\n"));
    let no = || review(false, "No rate.");
    let runner = FakeRunner::new([bad(), no(), bad(), no()]);
    let ended = run(&setup, &runner, &task).await.unwrap();
    assert_eq!((ended.status, ended.attempts), (TaskStatus::NeedsHuman, 2));
    let reason = ended.status_reason.unwrap();
    assert!(reason.contains("0 of 1 criteria met"), "{reason}");
    assert_eq!(landed(&setup), "", "nothing came into the folder");
    // Its folder stays for the person.
    let folder = setup.dir.path().join("worktrees").join(&setup.project.id);
    assert!(folder.join(&task.id).join("invoice.txt").exists());

    // Asked again, it starts anew with all its attempts, and the old work is kept in git.
    let runner = FakeRunner::new([names_the_rate(), review(true, "Yes.")]);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 1));
    let kept = git(setup.root(), &["for-each-ref", "refs/lodestone/left/"]);
    assert_eq!(kept.lines().count(), 1);
}

#[tokio::test]
async fn a_task_that_changes_nothing_says_why_and_is_not_repeated() {
    let setup = trusted().await;
    let task = setup.task().await;
    let runner = FakeRunner::new([works(|_| {})]);
    let ended = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(ended.status, TaskStatus::NeedsHuman);
    let reason = ended.status_reason.unwrap();
    assert!(reason.contains("Nothing was changed") && reason.contains("Added the rate."));
}

#[tokio::test]
async fn a_session_that_runs_out_of_turns_goes_on_in_a_new_one() {
    let setup = trusted().await;
    let task = setup.task().await;
    let out = json!({"subtype": "error_max_turns", "is_error": true});
    let runner = FakeRunner::new([
        ends_with(out).on_start(|spec| write(&spec.cwd, "invoice.txt", "half\n")),
        names_the_rate(),
        review(true, "Yes."),
    ]);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 2));
    assert!(runner.specs()[1].prompt.contains("stopped before its end"));
}

#[tokio::test]
async fn a_session_that_cannot_work_is_not_the_tasks_fault() {
    let setup = trusted().await;
    let task = setup.task().await;
    let signed_out = json!({"subtype": "success", "is_error": true, "result": "Not signed in"});
    for runner in [
        FakeRunner::new([ends_with(signed_out.clone())]),
        // Only the review fails.
        FakeRunner::new([names_the_rate(), ends_with(signed_out)]),
        // It cannot even start.
        FakeRunner::default(),
    ] {
        let error = run(&setup, &runner, &task).await.unwrap_err();
        assert!(matches!(error, TaskError::Run(_)), "{error}");
        let task = now(&setup, &task).await;
        assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
        assert_eq!(task.status_reason, Some(error.to_string()));
        assert_eq!(landed(&setup), "");
    }
    let running = setup.store.mark_interrupted_runs().await.unwrap();
    assert!(running.is_empty(), "no run is left open");
}

#[tokio::test]
async fn a_review_that_cannot_be_read_leaves_the_work_to_a_person() {
    let setup = trusted().await;
    let task = setup.task().await;
    let nonsense = || ends_with(json!({"subtype": "success", "is_error": false, "result": "Hm."}));
    let runner = FakeRunner::new([names_the_rate(), nonsense(), nonsense()]);
    let ended = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(ended.status, TaskStatus::NeedsHuman);
    let reason = ended.status_reason.unwrap();
    assert!(reason.contains("The review gave no answer"), "{reason}");
    let folder = setup.dir.path().join("worktrees").join(&setup.project.id);
    let text = std::fs::read_to_string(folder.join(&task.id).join("invoice.txt")).unwrap();
    assert_eq!(text, "total, rate\n", "the work is still there");
}

#[tokio::test]
async fn nothing_runs_without_trust() {
    let setup = Setup::new().await;
    let task = setup.task().await;
    let error = run(&setup, &FakeRunner::default(), &task)
        .await
        .unwrap_err();
    assert!(matches!(error, TaskError::NotTrusted));
    assert_eq!(now(&setup, &task).await.status, TaskStatus::Todo);
    assert!(!setup.dir.path().join("worktrees").exists());
}

#[tokio::test]
async fn a_project_that_cannot_be_checked_is_known_before_tokens_are_spent() {
    let mut setup = trusted().await;
    let task = setup.task().await;
    setup.project.settings.verify.lint = Some("no-such-program-here".into());
    let (id, settings) = (&setup.project.id, &setup.project.settings);
    setup
        .store
        .update_project_settings(id, settings)
        .await
        .unwrap();
    let runner = FakeRunner::default();
    let error = run(&setup, &runner, &task).await.unwrap_err();
    assert!(matches!(&error, TaskError::Checks(_)), "{error}");
    assert!(error.to_string().contains("not installed"), "{error}");
    assert!(runner.specs().is_empty());
    assert_eq!(now(&setup, &task).await.status, TaskStatus::Ready);
}

#[tokio::test]
async fn a_task_waits_for_what_it_needs_and_gets_its_summary() {
    let setup = trusted().await;
    let first = setup.task().await;
    let new = NewTask {
        project_id: setup.project.id.clone(),
        title: "Use the rate".into(),
        scope_paths: vec!["src/**".into()],
        acceptance_criteria: vec!["It is used".into()],
        depends_on: vec![first.id.clone()],
        ..Default::default()
    };
    let second = setup.store.create_task(&new).await.unwrap();
    let error = run(&setup, &FakeRunner::default(), &second)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("waits for another task"),
        "{error}"
    );

    let runner = FakeRunner::new([names_the_rate(), review(true, "Yes.")]);
    run(&setup, &runner, &first).await.unwrap();
    let again = run(&setup, &runner, &first).await.unwrap_err();
    assert!(again.to_string().contains("it is done"), "{again}");

    let uses = works(|p| {
        // The first task's work is there.
        assert!(std::fs::read_to_string(p.join("invoice.txt")).is_ok_and(|t| t.contains("rate")));
        write(p, "src/use.txt", "rate\n");
    });
    let runner = FakeRunner::new([uses, review(true, "Yes.")]);
    let done = run(&setup, &runner, &second).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert!(runner.specs()[0]
        .prompt
        .contains(", Add a rate:\nAdded the rate."));
    assert_eq!(landed(&setup), "invoice.txt\nsrc/use.txt");
}

#[tokio::test]
async fn two_tasks_that_changed_the_same_lines_need_a_person() {
    let setup = trusted().await;
    let task = setup.task().await;
    let root = setup.root().to_owned();
    let meanwhile = review(true, "Yes.").on_start(move |_| write(&root, "invoice.txt", "sum\n"));
    let runner = FakeRunner::new([names_the_rate(), meanwhile]);
    let ended = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(ended.status, TaskStatus::NeedsHuman);
    let reason = ended.status_reason.unwrap();
    assert!(reason.contains("same lines of invoice.txt"), "{reason}");
    let text = read(setup.root(), "invoice.txt");
    assert_eq!(text, "sum", "the other work stays");
}

#[tokio::test]
async fn work_is_checked_again_when_another_task_ended_meanwhile() {
    let setup = trusted().await;
    let task = setup.task().await;
    // Another task ends while this one is reviewed.
    let (root, store, other) = (
        setup.root().to_owned(),
        setup.store.clone(),
        setup.task().await,
    );
    let meanwhile = review(true, "Yes.").on_start(move |_| {
        write(&root, "other.txt", "other\n");
        let (store, id) = (store.clone(), other.id.clone());
        let ends = async move {
            use TaskStatus::{Done, InProgress, Ready, Verifying};
            for to in [Ready, InProgress, Verifying, Done] {
                store.set_task_status(&id, to, None).await.unwrap();
            }
            store.set_task_result(&id, None, Some("abc")).await.unwrap();
        };
        let ends = move || tokio::runtime::Runtime::new().unwrap().block_on(ends);
        std::thread::spawn(ends).join().unwrap();
    });
    let runner = FakeRunner::new([names_the_rate(), meanwhile, review(true, "Still.")]);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(runner.specs().len(), 3, "reviewed twice");
    let files = landed(&setup);
    assert!(files.contains("other.txt"));
    let text = read(setup.root(), "invoice.txt");
    assert_eq!(text, "total, rate");
    // The review saw only this task's change.
    assert!(!runner.specs()[2].prompt.contains("other.txt"));
}

#[tokio::test]
async fn what_a_check_leaves_behind_is_not_held_against_the_task() {
    let mut setup = trusted().await;
    let task = setup.task().await;
    setup.project.settings.verify.lint = Some("echo x > lint-report.xml".into());
    let (id, settings) = (&setup.project.id, &setup.project.settings);
    setup
        .store
        .update_project_settings(id, settings)
        .await
        .unwrap();
    let runner = FakeRunner::new([
        works(|p| write(p, "invoice.txt", "total!\n")),
        review(false, "No rate."),
        names_the_rate(),
        review(true, "Yes."),
    ]);
    let done = run(&setup, &runner, &task).await.unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    let reports = runs.iter().filter_map(|r| r.report.as_ref());
    for check in reports.flat_map(|r| &r.checks) {
        if check.kind == CheckKind::Scope {
            assert_eq!(check.status, CheckStatus::Passed, "{check:?}");
        }
    }
}

#[tokio::test]
async fn a_task_can_be_stopped_in_each_part() {
    let mut setup = trusted().await;
    let task = setup.task().await;

    // While Claude Code works.
    let slow = names_the_rate().with_delay(Duration::from_secs(60));
    let runner = FakeRunner::new([slow]);
    let stop = Stop::default();
    let error = run_with(&setup, &runner, &task, &stop, |event| {
        if let TaskEvent::Run(PlanningEvent::Started { .. }) = event {
            stop.ask();
        }
    })
    .await
    .unwrap_err();
    assert!(matches!(error, TaskError::Run(_)), "{error}");
    assert_eq!(now(&setup, &task).await.status, TaskStatus::Ready);

    // While the project's commands run: before the work, and after it.
    setup.project.settings.verify.lint =
        Some("grep -q rate invoice.txt || test -e ../../../fast || sleep 60".into());
    setup.project.settings.verify.build = Some("! grep -q rate invoice.txt || sleep 60".into());
    let (id, settings) = (&setup.project.id, &setup.project.settings);
    setup
        .store
        .update_project_settings(id, settings)
        .await
        .unwrap();
    for wanted in [TaskStep::Preparing, TaskStep::Checking] {
        let stop = Stop::default();
        let runner = FakeRunner::new([names_the_rate()]);
        let started = std::time::Instant::now();
        let error = run_with(&setup, &runner, &task, &stop, |event| {
            if matches!(event, TaskEvent::Step(step, _) if step == wanted) {
                let stop = stop.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    stop.ask();
                });
            }
        })
        .await
        .unwrap_err();
        assert!(error.to_string().contains("stopped"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(15));
        let task = now(&setup, &task).await;
        assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
        write(setup.dir.path(), "fast", "");
    }
    assert_eq!(landed(&setup), "");
}

#[tokio::test]
async fn a_project_that_is_no_repository_is_refused_with_the_reason() {
    let setup = trusted().await;
    let task = setup.task().await;
    std::fs::remove_dir_all(setup.root().join(".git")).unwrap();
    let error = run(&setup, &FakeRunner::default(), &task)
        .await
        .unwrap_err();
    assert!(matches!(error, TaskError::Git(_)), "{error}");
    let task = now(&setup, &task).await;
    assert_eq!(task.status, TaskStatus::Ready);
    assert_eq!(task.status_reason, Some(error.to_string()));
}

#[tokio::test]
async fn the_usage_of_a_run_is_kept_while_it_goes_on() {
    let setup = trusted().await;
    let task = setup.task().await;
    let block = json!({"type": "text", "text": "I begin."});
    let usage = json!({"input_tokens": 700, "output_tokens": 20});
    let message = json!({"id": "m1", "model": "sonnet", "content": [block], "usage": usage});
    let line = json!({"type": "assistant", "message": message}).to_string();
    // The second line comes much later than the first.
    let slow = lodestone_runner::fake::FakeScript::from_text(&format!("{line}\n{line}"))
        .with_delay(Duration::from_millis(400));
    let runner = FakeRunner::new([slow]);
    let seen = async {
        for _ in 0..1_000 {
            let runs = setup.store.list_task_runs(&task.id).await.unwrap();
            let now = runs.first().map(|r| (r.exit_status, r.usage.input_tokens));
            if let Some((RunExitStatus::Running, 700)) = now {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        false
    };
    let (_, seen) = tokio::join!(run(&setup, &runner, &task), seen);
    assert!(seen, "it was kept before the end");
}
