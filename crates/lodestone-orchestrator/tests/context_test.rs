//! What a task is told about its project's files, and when Claude Code is asked about them.
#![cfg(unix)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{ends_with, git, review, works, write, Setup, LIMIT};
use lodestone_domain::packet::{Packet, PartKind};
use lodestone_domain::scope::Scope;
use lodestone_domain::tokens::estimate_tokens;
use lodestone_domain::{RunExitStatus, RunKind, Task, TaskStatus};
use lodestone_git::Git;
use lodestone_orchestrator::context::look_at_files;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::stop::Stop;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::NewTask;
use serde_json::json;

/// A trusted project with six files that do not say what they are for, and one that does.
async fn project() -> Setup {
    let setup = Setup::new().await;
    for n in 1..=6 {
        write(
            setup.root(),
            &format!("src/part_{n}.py"),
            "def add(a, b): ...\n",
        );
    }
    write(
        setup.root(),
        "src/total.py",
        "\"\"\"Adds up invoices.\"\"\"\n",
    );
    write(setup.root(), ".env.production", "KEY=sk-very-secret\n");
    write(setup.root(), "src/server.pem", "very-secret\n");
    commit(&setup, "Parts");
    let trust = setup.store.trust_project(&setup.project.id).await;
    trust.expect("the test can be set up");
    setup
}

fn commit(setup: &Setup, message: &str) {
    git(setup.root(), &["add", "--all"]);
    git(setup.root(), &["commit", "--quiet", "-m", message]);
}

/// An answer that says of each part what it is for, and of a file nobody asked about.
fn purposes() -> FakeScript {
    let file = |path: String, purpose: &str| json!({"path": path, "purpose": purpose});
    let mut files: Vec<_> = (1..=5)
        .map(|n| file(format!("src/part_{n}.py"), &format!("Does\npart {n}.")))
        .collect();
    files.push(file("src/gone.py".into(), "Is not there."));
    let answer = json!({"files": files});
    ends_with(json!({"subtype": "success", "is_error": false, "structured_output": answer}))
}

fn change(text: &'static str) -> FakeScript {
    works(move |folder| write(folder, "invoice.txt", text))
}

async fn run(setup: &Setup, runner: &FakeRunner, stop: &Stop) -> (Task, Result<Task, TaskError>) {
    let task = setup.task().await;
    let all = TaskLoop::new(setup.planner(runner), Git).with_limit(LIMIT);
    let done = all.run(&task.id, stop, |_| {}).await;
    let now = setup.store.get_task(&task.id).await;
    (now.expect("the task is there"), done)
}

#[tokio::test]
async fn files_are_asked_about_once_for_each_content() {
    let setup = project().await;
    let good = || review(true, "Yes.");
    let runner = FakeRunner::new([purposes(), change("one\n"), good(), change("two\n"), good()]);
    let (task, done) = run(&setup, &runner, &Stop::default()).await;
    done.unwrap();
    let asked = &runner.specs()[0];
    assert_eq!(asked.model.as_deref(), Some("haiku"));
    assert_eq!(asked.setting_sources, [""]);
    assert!(asked
        .prompt
        .contains("<file path=\"src/part_1.py\">\ndef add"));
    assert!(!asked.prompt.contains("src/total.py"), "it says so itself");
    let told = &runner.specs()[1].prompt;
    for line in [
        "- src/part_1.py: Does part 1.\n    def add(a, b)\n",
        "- src/part_6.py\n",
        "- src/total.py: Adds up invoices.\n",
        "- invoice.txt",
    ] {
        assert!(told.contains(line), "{line} is not in {told}");
    }
    for spec in runner.specs() {
        for secret in ["secret", ".env", ".pem", "gone.py"] {
            assert!(!spec.prompt.contains(secret), "{secret}: {}", spec.prompt);
        }
    }
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    let kinds: Vec<_> = runs.iter().rev().map(|r| r.kind).collect();
    use RunKind::{Execute, Summarize, Verify};
    assert_eq!(kinds, [Summarize, Execute, Verify]);

    // Nothing is asked again, also not about the one that was left out.
    run(&setup, &runner, &Stop::default()).await.1.unwrap();
    assert_eq!(runner.specs().len(), 5);
    assert!(runner.specs()[3].prompt.contains("part_1.py: Does part 1."));
}

#[tokio::test]
async fn a_few_changed_files_keep_their_old_line_and_many_are_asked_about() {
    let setup = project().await;
    let good = || review(true, "Yes.");
    let runner = FakeRunner::new([purposes(), change("one\n"), good()]);
    run(&setup, &runner, &Stop::default()).await.1.unwrap();
    // The next plan starts from here.
    git(setup.root(), &["merge", "--quiet", "lodestone/tasks"]);
    // One fewer than is worth a question.
    for n in 1..=4 {
        write(
            setup.root(),
            &format!("src/part_{n}.py"),
            "def sub(): ...\n",
        );
    }
    commit(&setup, "Four");
    git(setup.root(), &["branch", "-D", "lodestone/tasks"]);
    let runner = FakeRunner::new([change("two\n"), good()]);
    run(&setup, &runner, &Stop::default()).await.1.unwrap();
    let told = &runner.specs()[0].prompt;
    assert!(told.contains("- src/part_1.py: Does part 1.\n    def sub()\n"));

    git(setup.root(), &["merge", "--quiet", "lodestone/tasks"]);
    write(setup.root(), "src/part_5.py", "def sub(): ...\n");
    commit(&setup, "One more");
    git(setup.root(), &["branch", "-D", "lodestone/tasks"]);
    let runner = FakeRunner::new([purposes(), change("three\n"), good()]);
    run(&setup, &runner, &Stop::default()).await.1.unwrap();
    let asked = &runner.specs()[0].prompt;
    assert_eq!(asked.matches("<file path=").count(), 5);
}

#[tokio::test]
async fn a_task_goes_on_when_nobody_says_what_the_files_are_for() {
    let setup = project().await;
    let failed =
        json!({"subtype": "error_during_execution", "is_error": true, "result": "Overloaded"});
    let runner = FakeRunner::new([ends_with(failed), change("one\n"), review(true, "Yes.")]);
    let (task, done) = run(&setup, &runner, &Stop::default()).await;
    done.unwrap();
    assert_eq!((task.status, task.attempts), (TaskStatus::Done, 1));
    assert!(runner.specs()[1]
        .prompt
        .contains("- src/part_1.py\n    def add"));
}

#[tokio::test]
async fn stop_also_ends_the_question_about_the_files() {
    let setup = project().await;
    let stop = Stop::default();
    let asked = stop.clone();
    let runner = FakeRunner::new([purposes().on_start(move |_| asked.ask())]);
    let (task, done) = run(&setup, &runner, &stop).await;
    let cancelled = matches!(
        done,
        Err(TaskError::Run(lodestone_planner::run::PlanningError::Run {
            status: RunExitStatus::Cancelled,
            ..
        }))
    );
    assert!(cancelled, "{done:?}");
    assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
    assert_eq!(runner.specs().len(), 1);
}

/// What each session that worked on the task was told, the first one first.
async fn packets(setup: &Setup, task: &Task) -> Vec<Packet> {
    let mut packets = Vec::new();
    let runs = setup.store.list_task_runs(&task.id).await;
    let runs = runs.expect("the runs are there");
    for run in runs.iter().rev().filter(|r| r.kind == RunKind::Execute) {
        let packet = setup.store.run_packet(&run.id).await;
        packets.extend(packet.expect("it can be read"));
    }
    packets
}

fn kinds(packet: &Packet) -> Vec<PartKind> {
    packet.parts.iter().map(|p| p.kind).collect()
}

#[tokio::test]
async fn a_packet_has_its_parts_in_order_and_is_exactly_what_is_sent() {
    use PartKind::{Architecture, Dependencies, Instructions, Map, Problems, Rules, Task};
    let setup = Setup::new().await;
    let id = setup.project.id.clone();
    setup.store.trust_project(&id).await.unwrap();
    let rules = format!("# Rules\n{}", "- Money is in cents.\n".repeat(600));
    write(setup.root(), ".lodestone/docs/RULES.md", &rules);
    write(
        setup.root(),
        ".lodestone/docs/ARCHITECTURE.md",
        "# Parts\nOne file.\n",
    );
    let good = || review(true, "Yes.");
    let runner = FakeRunner::new([change("one\n"), good()]);
    let (first, done) = run(&setup, &runner, &Stop::default()).await;
    done.unwrap();

    let new = NewTask {
        project_id: id,
        title: "Name the rate".into(),
        scope_paths: vec!["invoice.txt".into()],
        context_files: vec!["check.sh".into(), ".env".into()],
        acceptance_criteria: vec!["It has a name".into()],
        depends_on: vec![first.id.clone()],
        ..Default::default()
    };
    let second = setup.store.create_task(&new).await.unwrap();
    let break_it = works(|folder| {
        write(folder, "invoice.txt", "two\n");
        write(folder, "broken", "");
    });
    let mend = works(|folder| std::fs::remove_file(folder.join("broken")).unwrap());
    let runner = FakeRunner::new([break_it, mend, good()]);
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    all.run(&second.id, &Stop::default(), |_| {}).await.unwrap();

    let told = packets(&setup, &second).await;
    assert_eq!(told.len(), 2);
    for (packet, spec) in told.iter().zip(runner.specs()) {
        assert_eq!(packet.prompt, spec.prompt);
        let sum: usize = packet.parts.iter().map(|p| p.tokens).sum();
        assert_eq!(sum, estimate_tokens(&packet.prompt));
        // Each part stands behind the one before.
        let places = [
            "# Rules",
            "# Parts",
            "Name the rate",
            "Add a rate:\nAdded the rate.",
            "<map>\n- check.sh\n",
        ];
        let places = places.map(|text| packet.prompt.find(text).unwrap());
        assert!(places.is_sorted(), "{places:?}");
        assert!(!packet.prompt.contains(".env"));
        let rules = &packet.parts[0];
        assert!(rules.tokens <= 1_500 && rules.note.contains("only its beginning"));
        assert_eq!(packet.parts[3].note, first.key);
    }
    let before = [Rules, Architecture, Task, Dependencies, Map];
    assert_eq!(kinds(&told[0]), [&before[..], &[Instructions]].concat());
    let after = [&before[..], &[Problems, Instructions]].concat();
    assert_eq!(kinds(&told[1]), after);
    assert!(told[1].prompt.contains("broken is there"));
}

/// Answers each session by what it is asked: about files with `said`, else with a change of its own.
fn by_question(said: impl Fn() -> FakeScript + Send + Sync + 'static) -> FakeRunner {
    let changes = AtomicUsize::new(0);
    FakeRunner::answering(move |spec| {
        if spec.prompt.contains("<file path=") {
            said()
        } else if spec.prompt.contains("Decide whether") {
            review(true, "Yes.")
        } else {
            let text = format!("{}\n", changes.fetch_add(1, Ordering::Relaxed));
            works(move |folder| write(folder, "invoice.txt", &text))
        }
    })
}

fn says(files: &[(&str, &str)]) -> FakeScript {
    let one = |(path, purpose): &(&str, &str)| json!({"path": path, "purpose": purpose});
    let answer = json!({"files": files.iter().map(one).collect::<Vec<_>>()});
    ends_with(json!({"subtype": "success", "is_error": false, "structured_output": answer}))
}

/// How many questions about files there were.
fn questions(runner: &FakeRunner) -> usize {
    let specs = runner.specs();
    let asked = specs.iter().filter(|s| s.prompt.contains("<file path="));
    asked.count()
}

/// The next plan starts from what the tasks made.
fn next_plan(setup: &Setup) {
    git(setup.root(), &["merge", "--quiet", "lodestone/tasks"]);
    git(setup.root(), &["branch", "-D", "lodestone/tasks"]);
}

#[tokio::test]
async fn a_question_has_what_files_declare_and_never_what_is_in_them() {
    let setup = project().await;
    for (file, text) in [
        (
            "src/settings.py",
            "SECRET_KEY = 'hunter2'\ndef load(): ...\n",
        ),
        ("src/plain.py", "KEY = 'hunter2'\n"),
        ("src/database.yml", "password: hunter2\n"),
        ("src/run.sh", "TOKEN=hunter2\n"),
        ("src/.env_production", "KEY=hunter2\n"),
        ("src/server.key.bak", "hunter2\n"),
    ] {
        write(setup.root(), file, text);
    }
    commit(&setup, "More");
    let runner = by_question(|| says(&[("src/part_1.py", "Adds.")]));
    run(&setup, &runner, &Stop::default()).await.1.unwrap();
    let specs = runner.specs();
    let asked = &specs[0];
    assert!(asked
        .prompt
        .contains("<file path=\"src/settings.py\">\ndef load()\n</file>"));
    assert_eq!(asked.tools, [""], "it has nothing to read");
    for spec in &specs {
        for secret in ["hunter2", ".env_production", "server.key"] {
            assert!(!spec.prompt.contains(secret), "{secret}: {}", spec.prompt);
        }
    }
    assert!(specs[1].prompt.contains("- src/database.yml\n"));
}

#[tokio::test]
async fn an_answer_without_a_file_takes_nothing_away() {
    let setup = project().await;
    let names: Vec<_> = (1..=6).map(|n| format!("src/part_{n}.py")).collect();
    let dotted: Vec<_> = names.iter().map(|n| format!("./{n}")).collect();
    let good = move || {
        says(
            &dotted
                .iter()
                .map(|n| (n.as_str(), "Old good line."))
                .collect::<Vec<_>>(),
        )
    };
    run(&setup, &by_question(good), &Stop::default())
        .await
        .1
        .unwrap();
    next_plan(&setup);
    for name in &names {
        write(setup.root(), name, "def other(): ...\n");
    }
    commit(&setup, "Others");
    // Nothing that was asked for is in the answer, and then one file is.
    for (said, line) in [
        (vec![], "Old good line."),
        (vec![("src/part_1.py", "New.")], "New."),
    ] {
        let runner = by_question(move || says(&said));
        run(&setup, &runner, &Stop::default()).await.1.unwrap();
        assert_eq!(questions(&runner), 1);
        let told = &runner.specs()[1].prompt;
        assert!(
            told.contains(&format!("- src/part_1.py: {line}\n")),
            "{told}"
        );
        assert!(told.contains("- src/part_6.py: Old good line.\n"), "{told}");
    }
}

#[tokio::test]
async fn a_content_that_is_known_is_not_asked_about_at_another_place_or_time() {
    let setup = project().await;
    let write_all = |text: &str| {
        for n in 1..=6 {
            write(
                setup.root(),
                &format!("src/part_{n}.py"),
                &format!("def {text}_{n}(): ...\n"),
            );
        }
    };
    let answer = || {
        let names: Vec<_> = (1..=6).map(|n| format!("src/part_{n}.py")).collect();
        says(
            &names
                .iter()
                .map(|n| (n.as_str(), "Counts."))
                .collect::<Vec<_>>(),
        )
    };
    write_all("first");
    commit(&setup, "First");
    for (step, asks) in [
        ("first", 1),
        ("second", 1),
        ("first again", 0),
        ("moved", 0),
    ] {
        match step {
            "second" => write_all("second"),
            "first again" => write_all("first"),
            "moved" => drop(git(setup.root(), &["mv", "src", "lib"])),
            _ => {}
        }
        if step != "first" {
            commit(&setup, step);
        }
        let runner = by_question(answer);
        run(&setup, &runner, &Stop::default()).await.1.unwrap();
        assert_eq!(questions(&runner), asks, "{step}");
        next_plan(&setup);
    }
}

#[tokio::test]
async fn a_question_nobody_can_answer_is_not_paid_for_again() {
    let setup = project().await;
    let bad = json!({"subtype": "success", "is_error": false, "result": "I cannot do that"});
    let runner = by_question(move || ends_with(bad.clone()));
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    for _ in 0..3 {
        let task = setup.task().await;
        all.run(&task.id, &Stop::default(), |_| {}).await.unwrap();
    }
    assert_eq!(questions(&runner), 1);
}

#[tokio::test]
async fn two_tasks_at_once_ask_once() {
    let setup = project().await;
    let slow = || purposes().with_delay(std::time::Duration::from_millis(400));
    let runner = by_question(slow);
    let all = TaskLoop::new(setup.planner(&runner), Git).with_limit(LIMIT);
    let (a, b) = (setup.task().await, setup.task().await);
    let (one, two) = (Stop::default(), Stop::default());
    let _ = tokio::join!(all.run(&a.id, &one, |_| {}), all.run(&b.id, &two, |_| {}));
    assert_eq!(questions(&runner), 1);
}

#[tokio::test]
async fn a_question_and_a_map_have_an_end() {
    let setup = project().await;
    for n in 0..80 {
        let text: String = (0..40)
            .map(|d| format!("def number_{d}_of_{n}(first, second, third): ...\n"))
            .collect();
        write(setup.root(), &format!("src/many_{n}.py"), &text);
    }
    // Longer than a file that is read. It still has its place on the map.
    write(
        setup.root(),
        "src/a_big.py",
        &format!("\"\"\"Is read.\"\"\"\n{}", "def a(): ...\n".repeat(30_000)),
    );
    commit(&setup, "Many");
    let runner = by_question(|| says(&[]));
    let (task, done) = run(&setup, &runner, &Stop::default()).await;
    done.unwrap();
    let asked = &runner.specs()[0].prompt;
    assert_eq!(asked.matches("<file path=").count(), 40);
    assert!(asked.len() < 40 * 1_400 && !asked.contains("a_big"));
    let packet = &packets(&setup, &task).await[0];
    let map = packet
        .parts
        .iter()
        .find(|p| p.kind == PartKind::Map)
        .unwrap();
    assert!(map.tokens <= 2_000 && map.tokens > 1_500, "{}", map.tokens);
    assert!(packet.prompt.contains("- src/a_big.py\n"));
}

#[tokio::test]
async fn a_broken_prompt_for_the_files_is_told_before_the_work() {
    let setup = project().await;
    write(
        setup.root(),
        ".lodestone/prompts/purposes.md",
        "Say it: {{file}}\n",
    );
    let runner = by_question(purposes);
    let (task, done) = run(&setup, &runner, &Stop::default()).await;
    assert!(done.is_err());
    assert!(task.status_reason.unwrap().contains("purposes.md"));
    assert!(runner.specs().is_empty());
}

#[tokio::test]
async fn a_password_that_a_test_prints_is_not_kept() {
    let setup = Setup::new().await;
    let check = "test ! -e broken || { echo 'postgres://app:hunter2@db is broken'; exit 1; }\n";
    write(setup.root(), "check.sh", check);
    commit(&setup, "Check");
    setup.store.trust_project(&setup.project.id).await.unwrap();
    let break_it = works(|folder| {
        write(folder, "invoice.txt", "1\n");
        write(folder, "broken", "");
    });
    let mend = works(|folder| std::fs::remove_file(folder.join("broken")).unwrap());
    let runner = FakeRunner::new([break_it, mend, review(true, "Yes.")]);
    let (task, done) = run(&setup, &runner, &Stop::default()).await;
    done.unwrap();
    let told = packets(&setup, &task).await;
    assert!(
        told[1]
            .prompt
            .contains("postgres://app:[hidden]@db is broken"),
        "{}",
        told[1].prompt
    );
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    assert!(!serde_json::to_string(&runs).unwrap().contains("hunter2"));
}

#[tokio::test]
async fn a_clone_without_all_contents_still_has_a_map() {
    let setup = project().await;
    git(setup.root(), &["config", "uploadpack.allowFilter", "true"]);
    let clone = setup.dir.path().join("clone");
    let from = format!("file://{}", setup.root().display());
    let to = clone.display().to_string();
    git(
        setup.dir.path(),
        &[
            "clone",
            "--quiet",
            "--filter=blob:none",
            "--sparse",
            &from,
            &to,
        ],
    );
    std::fs::rename(setup.root(), setup.dir.path().join("gone")).unwrap();
    let scope = Scope::new(&["src/**".to_owned()]).unwrap();
    let files = look_at_files(&Git, &clone, "HEAD", &[], &scope)
        .await
        .unwrap();
    assert!(files.map(1_000).text.contains("- src/part_1.py\n"));
}
