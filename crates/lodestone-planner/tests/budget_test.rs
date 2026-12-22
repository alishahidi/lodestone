//! Every run asks the budget first, and is stopped at a limit. Claude Code is faked, the database is
//! real.

use std::time::Duration;

use lodestone_domain::{
    BudgetRules, BudgetScope, Project, ProjectSettings, RunExitStatus, RunKind, Usage,
};
use lodestone_planner::run::{Planner, PlanningError};
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::{event_kinds, NewProject, NewRun, Store, DB_FILE_NAME};
use serde_json::json;

/// Ten messages of 2,000 tokens each, then the result.
const LONG_RUN: &str = include_str!("../../lodestone-runner/tests/fixtures/budget.jsonl");

struct Setup {
    store: Store,
    project: Project,
    dir: tempfile::TempDir,
}

impl Setup {
    /// A project that used this many tokens already, with a limit of 100,000 a day.
    async fn used(tokens: i64) -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let store = Store::open(&dir.path().join(DB_FILE_NAME))
            .await
            .expect("the test can be set up");
        let workspace = store
            .create_workspace("Acme", "")
            .await
            .expect("the test can be set up");
        let new = NewProject {
            workspace_id: workspace.id,
            name: "billing-api".into(),
            root_path: dir.path().display().to_string(),
            stack_hint: String::new(),
            settings: ProjectSettings::default(),
        };
        let project = store
            .create_project(&new)
            .await
            .expect("the test can be set up");
        let earlier = NewRun {
            project_id: project.id.clone(),
            task_id: None,
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = store
            .create_run(&earlier)
            .await
            .expect("the test can be set up");
        let usage = Usage {
            output_tokens: tokens,
            ..Default::default()
        };
        store
            .set_run_usage(&run.id, &usage)
            .await
            .expect("the test can be set up");
        let daily = store.set_limit(BudgetScope::Daily, None, Some(100_000));
        daily.await.expect("the test can be set up");
        Self {
            store,
            project,
            dir,
        }
    }

    /// Asks for questions, which uses `opus`.
    async fn ask(&self, runner: &FakeRunner) -> Result<(), PlanningError> {
        let planner = Planner::new(runner.clone(), self.store.clone(), self.dir.path());
        let asked = planner.questions(&self.project, "Add a dark theme", |_| {});
        asked.await.map(drop)
    }
}

fn answers() -> FakeScript {
    let result = json!({"type": "result", "subtype": "success", "is_error": false,
        "session_id": "s", "structured_output": {"questions": []}, "total_cost_usd": 0.01,
        "usage": {"input_tokens": 10, "output_tokens": 5}});
    FakeScript::from_text(&result.to_string())
}

#[tokio::test]
async fn before_70_percent_nothing_changes() {
    let setup = Setup::used(69_999).await;
    let runner = FakeRunner::new([answers()]);
    setup.ask(&runner).await.unwrap();
    assert_eq!(runner.specs()[0].model.as_deref(), Some("opus"));
}

#[tokio::test]
async fn from_70_percent_a_run_gets_the_next_cheaper_model() {
    let setup = Setup::used(70_000).await;
    let runner = FakeRunner::new([answers()]);
    setup.ask(&runner).await.unwrap();
    assert_eq!(runner.specs()[0].model.as_deref(), Some("sonnet"));
    // What is recorded is what was used, and the activity says why.
    let id = &setup.project.id;
    let runs = setup.store.list_runs(id, 1).await.unwrap();
    assert_eq!(runs[0].model, "sonnet");
    let events = setup.store.list_project_events(id, 10).await.unwrap();
    let near = events
        .iter()
        .find(|e| e.kind == event_kinds::BUDGET_THRESHOLD);
    let expected = json!({"scope": "daily", "percent": 70, "from": "opus", "to": "sonnet"});
    assert_eq!(near.unwrap().payload, expected);
}

#[tokio::test]
async fn the_user_can_keep_the_model() {
    let setup = Setup::used(70_000).await;
    let rules = BudgetRules {
        step_down: false,
        ..Default::default()
    };
    setup.store.set_budget_rules(&rules).await.unwrap();
    let runner = FakeRunner::new([answers()]);
    setup.ask(&runner).await.unwrap();
    assert_eq!(runner.specs()[0].model.as_deref(), Some("opus"));
}

#[tokio::test]
async fn from_90_percent_no_run_starts() {
    let setup = Setup::used(90_000).await;
    let runner = FakeRunner::new([answers()]);
    let refused = setup.ask(&runner).await.unwrap_err();
    assert!(matches!(refused, PlanningError::Budget(_)));
    let text = refused.to_string();
    assert!(text.contains("90% of today's budget"), "{text}");
    assert_eq!(runner.specs().len(), 0);
    let runs = setup.store.list_runs(&setup.project.id, 9).await.unwrap();
    assert_eq!(runs.len(), 1, "a run that never was is not recorded");
}

#[tokio::test]
async fn a_run_is_stopped_when_it_reaches_the_limit() {
    let setup = Setup::used(89_000).await;
    let long = FakeScript::from_text(LONG_RUN).with_delay(Duration::from_millis(20));
    let stopped = setup.ask(&FakeRunner::new([long])).await.unwrap_err();
    assert!(matches!(stopped, PlanningError::Budget(_)), "{stopped}");
    let runs = setup.store.list_runs(&setup.project.id, 1).await.unwrap();
    assert_eq!(runs[0].exit_status, RunExitStatus::BudgetStopped);
    assert_eq!(runs[0].error, Some(stopped.to_string()));
    let used = runs[0].usage.input_tokens + runs[0].usage.output_tokens;
    // The sixth message reaches it. A little later is fine, the whole 20,000 is not.
    assert!((12_000..20_000).contains(&used), "{used}");
}

#[tokio::test]
async fn a_limit_that_is_raised_lets_the_run_go_on() {
    let setup = Setup::used(89_000).await;
    let store = setup.store.clone();
    let long = FakeScript::from_text(LONG_RUN).with_delay(Duration::from_millis(20));
    let raise = async {
        tokio::time::sleep(Duration::from_millis(60)).await;
        let raised = store.set_limit(BudgetScope::Daily, None, Some(1_000_000));
        raised.await.unwrap();
    };
    let runner = FakeRunner::new([long, answers()]);
    let (asked, ()) = tokio::join!(setup.ask(&runner), raise);
    // Its answer was no answer, so it was asked once more.
    asked.unwrap();
    assert_eq!(runner.specs().len(), 2);
}

#[tokio::test]
async fn what_is_recorded_is_the_model_that_answered() {
    let setup = Setup::used(0).await;
    // `opus` is asked for, and every message is from claude-sonnet-5-5.
    let long = FakeScript::from_text(LONG_RUN);
    let _ = setup.ask(&FakeRunner::new([long, answers()])).await;
    let runs = setup.store.list_runs(&setup.project.id, 9).await.unwrap();
    let models: Vec<_> = runs.iter().map(|r| r.model.as_str()).collect();
    assert!(models.contains(&"claude-sonnet-5-5"), "{models:?}");
}
