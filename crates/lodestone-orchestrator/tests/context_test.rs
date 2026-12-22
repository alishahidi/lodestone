//! What a task is told about its project's files, and when Claude Code is asked about them.
#![cfg(unix)]

mod common;

use common::{ends_with, git, review, works, write, Setup, LIMIT};
use lodestone_domain::packet::{Packet, PartKind};
use lodestone_domain::tokens::estimate_tokens;
use lodestone_domain::{RunExitStatus, RunKind, Task, TaskStatus};
use lodestone_git::Git;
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
    // With the file of the task before, four are different.
    for n in 1..=3 {
        write(
            setup.root(),
            &format!("src/part_{n}.py"),
            "def sub(): ...\n",
        );
    }
    commit(&setup, "Three");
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
