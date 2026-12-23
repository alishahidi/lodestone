//! Planning runs with a fake Claude Code and a real database.

use std::path::Path;

use lodestone_domain::{JobSize, PermissionMode, Project, ProjectSettings, RunExitStatus, RunKind};
use lodestone_planner::run::{Evidence, Planner, PlanningError, PlanningEvent};
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::{Activity, CancelReason};
use lodestone_store::{NewProject, NewTask, Store, DB_FILE_NAME};
use serde_json::{json, Value};

const GOOD_PLAN: &str = include_str!("../examples/plans/good.json");
const BROKEN_PLAN: &str = include_str!("../examples/plans/broken.json");

struct Setup {
    store: Store,
    project: Project,
    dir: tempfile::TempDir,
}

impl Setup {
    async fn new() -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let store = Store::open(&dir.path().join(DB_FILE_NAME))
            .await
            .expect("the test can be set up");
        let root = dir.path().join("billing-api");
        std::fs::create_dir(&root).expect("the test can be set up");
        let workspace = store
            .create_workspace("Acme", "")
            .await
            .expect("the test can be set up");
        let project = store
            .create_project(&NewProject {
                workspace_id: workspace.id,
                name: "billing-api".into(),
                root_path: root.display().to_string(),
                stack_hint: String::new(),
                settings: ProjectSettings::default(),
            })
            .await
            .expect("the test can be set up");
        Self {
            store,
            project,
            dir,
        }
    }

    fn planner(&self, runner: &FakeRunner) -> Planner<FakeRunner> {
        Planner::new(runner.clone(), self.store.clone(), self.dir.path())
    }

    /// How each run ended and its error, oldest first.
    async fn runs(&self) -> Vec<(RunExitStatus, Option<String>)> {
        let mut runs = self
            .store
            .list_runs(&self.project.id, 10)
            .await
            .expect("the test can be set up");
        runs.reverse();
        runs.into_iter().map(|r| (r.exit_status, r.error)).collect()
    }
}

fn size(reasons: &[&str]) -> Value {
    json!({"size": "small", "reasons": reasons, "tags": ["ui"],
        "token_estimates": {"small": 40_000, "medium": 90_000, "large": 300_000}})
}

/// A run that ends with this result event.
fn ends_with(mut fields: Value) -> FakeScript {
    fields["type"] = json!("result");
    fields["session_id"] = json!("sess-1");
    fields["total_cost_usd"] = json!(0.01);
    fields["usage"] = json!({"input_tokens": 10, "output_tokens": 5});
    FakeScript::from_text(&fields.to_string())
}

fn answers(answer: &Value) -> FakeScript {
    ends_with(json!({"subtype": "success", "is_error": false, "structured_output": answer}))
}

#[tokio::test]
async fn a_right_answer_needs_one_run() {
    let setup = Setup::new().await;
    let runner = FakeRunner::new([answers(&size(&["One button."]))]);
    let answer = setup
        .planner(&runner)
        .size(&setup.project, "Add a dark theme", |_| {})
        .await
        .unwrap();
    assert_eq!(answer.size, JobSize::Small);

    let specs = runner.specs();
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].cwd, Path::new(&setup.project.root_path));
    // Not plan mode: that one writes a file to `~/.claude/plans` in each run.
    assert_eq!(specs[0].permission_mode, Some(PermissionMode::DontAsk));
    assert_eq!(specs[0].tools, ["Read", "Glob", "Grep"]);
    // A project's settings can start programs, also in plan mode: none are loaded.
    assert_eq!(specs[0].setting_sources, [""]);
    assert_eq!(specs[0].model.as_deref(), Some("haiku"));
    assert!(specs[0]
        .json_schema
        .as_ref()
        .unwrap()
        .contains("token_estimates"));
    assert!(specs[0].prompt.contains("Add a dark theme"));

    let run = &setup.store.list_runs(&setup.project.id, 10).await.unwrap()[0];
    assert_eq!(run.kind, RunKind::Route);
    assert_eq!(run.exit_status, RunExitStatus::Success);
    assert_eq!(run.session_id.as_deref(), Some("sess-1"));
    assert_eq!((run.usage.input_tokens, run.usage.cost_usd), (10, 0.01));
    let log = std::fs::read_to_string(run.log_path.as_ref().unwrap()).unwrap();
    assert!(log.contains("One button."));
}

#[tokio::test]
async fn a_wrong_answer_is_asked_again_with_every_reason() {
    let setup = Setup::new().await;
    let broken: Value = serde_json::from_str(BROKEN_PLAN).unwrap();
    let good: Value = serde_json::from_str(GOOD_PLAN).unwrap();
    let runner = FakeRunner::new([answers(&broken), answers(&good)]);
    let mut started = 0;
    let plan = setup
        .planner(&runner)
        .roadmap(
            &setup.project,
            "Invoices in many currencies",
            JobSize::Large,
            "Rates are fixed on issue.",
            |event| {
                if matches!(event, PlanningEvent::Started { .. }) {
                    started += 1;
                }
            },
        )
        .await
        .unwrap();
    assert_eq!(plan.tasks().count(), 5);
    assert_eq!(started, 2);

    let second = &runner.specs()[1];
    for part in [
        "Invoices in many currencies",
        "Rates are fixed on issue.",
        "../web-app/src/report.ts",
        "- Task T3 has no acceptance criteria.",
        "- These tasks wait for each other: T1 -> T3 -> T1.",
    ] {
        assert!(second.prompt.contains(part), "{part}");
    }
    assert_eq!(second.json_schema, runner.specs()[0].json_schema);

    let runs = setup.runs().await;
    assert_eq!(runs[0].0, RunExitStatus::Failed);
    assert!(runs[0]
        .1
        .as_ref()
        .unwrap()
        .contains("Task T4 has no scope."));
    assert_eq!(runs[1], (RunExitStatus::Success, None));
    // Both runs were paid for.
    let usage = setup.store.usage_for_project(&setup.project.id).await;
    assert_eq!(usage.unwrap().input_tokens, 20);
}

#[tokio::test]
async fn it_is_asked_again_only_once() {
    let setup = Setup::new().await;
    let runner = FakeRunner::new([
        answers(&size(&[])),
        answers(&size(&["", "ok"])),
        answers(&size(&["Too late."])),
    ]);
    let error = setup
        .planner(&runner)
        .size(&setup.project, "Add a dark theme", |_| {})
        .await
        .unwrap_err();
    // The reasons are those of the last answer.
    assert!(
        matches!(&error, PlanningError::Rejected(r)
        if r.reasons == ["The size has no text in one of its reasons."]),
        "{error}"
    );
    assert_eq!(runner.specs().len(), 2);
}

#[tokio::test]
async fn an_answer_given_only_as_text_is_read_too() {
    let setup = Setup::new().await;
    let text = |t: &str| ends_with(json!({"subtype": "success", "is_error": false, "result": t}));
    let runner = FakeRunner::new([
        text("I think it is small."),
        text(&json!({"questions": []}).to_string()),
    ]);
    let answer = setup
        .planner(&runner)
        .questions(&setup.project, "Add a dark theme", |_| {})
        .await
        .unwrap();
    assert!(answer.questions.is_empty());
    assert!(runner.specs()[1].prompt.contains("I think it is small."));
}

#[tokio::test]
async fn a_run_that_fails_is_not_asked_again() {
    let setup = Setup::new().await;
    let runner = FakeRunner::new([
        ends_with(json!({"subtype": "success", "is_error": true, "result": "Not signed in"})),
        answers(&size(&["Never used."])),
    ]);
    let error = setup
        .planner(&runner)
        .size(&setup.project, "Add a dark theme", |_| {})
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Not signed in"), "{error}");
    assert_eq!(runner.specs().len(), 1);
    assert_eq!(
        setup.runs().await,
        [(RunExitStatus::Failed, Some("Not signed in".into()))]
    );
}

#[tokio::test]
async fn a_run_that_goes_in_circles_says_with_what_and_keeps_secrets() {
    let setup = Setup::new().await;
    let fails = |id: &str| {
        let call =
            json!({"type": "tool_use", "id": id, "name": "Bash", "input": {"command": "make"}});
        let error = "Exit code 1\nerror: cannot reach postgres://app:hunter22@db/billing";
        let result =
            json!({"type": "tool_result", "tool_use_id": id, "is_error": true, "content": error});
        [
            json!({"type": "assistant", "message": {"id": id, "content": [call]}}),
            json!({"type": "user", "message": {"content": [result]}}),
        ]
    };
    let lines: Vec<_> = ["a", "b", "c"].iter().flat_map(|id| fails(id)).collect();
    let text: Vec<_> = lines.iter().map(Value::to_string).collect();
    let mut told = Vec::new();
    setup
        .planner(&FakeRunner::new([FakeScript::from_text(&text.join("\n"))]))
        .size(&setup.project, "Add a dark theme", |event| {
            if let PlanningEvent::Circles {
                error,
                count,
                first_call,
            } = event
            {
                told.push((error, count, first_call));
            }
        })
        .await
        .unwrap_err();
    let shown = "error: cannot reach postgres://app:[hidden]@db/billing";
    assert_eq!(told, [(shown.to_owned(), 3, "a".to_owned())]);
    let error = format!("Stopped: the same error came back 3 times: \"{shown}\"");
    assert_eq!(
        setup.runs().await,
        [(RunExitStatus::LoopDetected, Some(error))]
    );
}

#[tokio::test]
async fn a_cancelled_run_is_not_asked_again() {
    let setup = Setup::new().await;
    let runner = FakeRunner::new([answers(&size(&[])), answers(&size(&["Never used."]))]);
    let error = setup
        .planner(&runner)
        .size(&setup.project, "Add a dark theme", |event| {
            if let PlanningEvent::Started { canceller, .. } = event {
                canceller.cancel(CancelReason::User);
            }
        })
        .await
        .unwrap_err();
    let cancelled = RunExitStatus::Cancelled;
    assert!(matches!(error, PlanningError::Run { status, .. } if status == cancelled));
    assert_eq!(runner.specs().len(), 1);
    assert_eq!(setup.runs().await[0].0, cancelled);
}

#[tokio::test]
async fn a_run_that_cannot_start_is_not_left_running() {
    let setup = Setup::new().await;
    let error = setup
        .planner(&FakeRunner::default())
        .size(&setup.project, "Add a dark theme", |_| {})
        .await
        .unwrap_err();
    assert!(matches!(error, PlanningError::Start(_)));
    assert_eq!(setup.runs().await[0].0, RunExitStatus::Failed);
}

#[tokio::test]
async fn a_project_can_use_its_own_prompt() {
    let setup = Setup::new().await;
    let prompts = Path::new(&setup.project.root_path).join(".lodestone/prompts");
    std::fs::create_dir_all(&prompts).unwrap();
    std::fs::write(prompts.join("size.md"), "Acme style: {{request}}").unwrap();
    let runner = FakeRunner::new([answers(&size(&["One button."]))]);
    let planner = setup.planner(&runner);
    let ask = || planner.size(&setup.project, "Add a dark theme", |_| {});
    ask().await.unwrap();
    assert_eq!(runner.specs()[0].prompt, "Acme style: Add a dark theme");

    // A broken one, even the one for asking again, is found before any tokens are spent.
    std::fs::write(prompts.join("correct.md"), "Try again.").unwrap();
    assert!(matches!(ask().await, Err(PlanningError::Template(_))));
    assert_eq!(runner.specs().len(), 1);
}

#[tokio::test]
async fn whoever_waits_hears_what_claude_code_does() {
    let setup = Setup::new().await;
    let read = json!({"type": "assistant", "message": {"id": "m", "content": [
        {"type": "tool_use", "id": "t", "name": "Read", "input": {"file_path": "/p/invoice.py"}}]}});
    let lost = json!({"type": "system", "subtype": "api_retry", "attempt": 1, "max_retries": 10,
        "error_status": null});
    let mut script = answers(&size(&["One button."]));
    // The same twice is news once.
    script
        .lines
        .splice(0..0, [&read, &read, &lost].map(Value::to_string));
    let mut heard = Vec::new();
    setup
        .planner(&FakeRunner::new([script]))
        .size(&setup.project, "Add a dark theme", |event| {
            if let PlanningEvent::Doing(activity) = event {
                heard.push(activity);
            }
        })
        .await
        .unwrap();
    let reading = Activity::Reading {
        file: "invoice.py".into(),
    };
    let retrying = Activity::Retrying {
        attempt: 1,
        max: 10,
        status: None,
    };
    assert_eq!(heard, [reading, retrying]);
}

#[tokio::test]
async fn a_review_judges_every_criterion_of_the_task_in_its_own_folder() {
    let setup = Setup::new().await;
    let task = setup
        .store
        .create_task(&NewTask {
            project_id: setup.project.id.clone(),
            title: "Round the totals".into(),
            description: "Half up.".into(),
            acceptance_criteria: vec!["Totals are rounded".into(), "A test shows it".into()],
            ..Default::default()
        })
        .await
        .unwrap();
    let judged = |numbers: &[u32]| {
        let one = |n| json!({"number": n, "met": true, "reason": "See invoice.py."});
        answers(&json!({"criteria": numbers.iter().map(one).collect::<Vec<_>>()}))
    };
    let runner = FakeRunner::new([judged(&[1]), judged(&[1, 2])]);
    let folder = setup.dir.path().join("worktree");
    let planner = setup.planner(&runner);
    let evidence = Evidence {
        links: "Invoices REST v2",
        messages: "amount is gone",
        checks: "Build passed",
        change: "+x",
    };
    let review = planner.review(&setup.project, &task, &folder, evidence, |_| {});
    assert_eq!(review.await.unwrap().criteria.len(), 2);

    let specs = runner.specs();
    assert!(specs[1].prompt.contains("Criterion 2 was not judged."));
    for part in [
        "Round the totals",
        "2. A test shows it",
        "Build passed",
        "+x",
        "Invoices REST v2",
        "amount is gone",
    ] {
        assert!(specs[0].prompt.contains(part), "{part}");
    }
    // It reads what a task changed, so it may start nothing either.
    assert_eq!(specs[0].cwd, folder);
    assert_eq!(specs[0].setting_sources, [""]);
    assert_eq!(specs[0].tools, ["Read", "Glob", "Grep"]);
    let runs = setup.store.list_task_runs(&task.id).await.unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].kind, RunKind::Verify);
}
