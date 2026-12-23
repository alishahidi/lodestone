//! What a plan for several projects must not carry from one project to another.

use lodestone_planner::run::Planner;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::{NewProject, Store, DB_FILE_NAME};
use serde_json::json;

#[tokio::test]
async fn a_key_of_one_project_does_not_get_into_the_task_of_another() {
    let key = "AKIAIOSFODNN7EXAMPLE";
    let more = format!("The tests of billing-api use the key {key}.");
    let told = told_to_web(&more, "The field is `amountMinor`.").await;
    assert!(!told.contains(key), "web-app is told: {told}");
}

/// A sign that nobody sees stands in the key. It is taken out only after the secrets were hidden.
#[tokio::test]
async fn a_key_with_a_hidden_sign_does_not_get_into_the_contract() {
    let told = told_to_web("", "The key is AKIA\u{200b}IOSFODNN7EXAMPLE.").await;
    assert!(
        !told.contains("AKIAIOSFODNN7EXAMPLE"),
        "web-app is told: {told}"
    );
}

/// What the session in web-app is told, when the planner answers with this in its task and in the contract.
async fn told_to_web(more: &str, contract: &str) -> String {
    let dir = tempfile::tempdir().expect("the test can go on");
    let store = Store::open(&dir.path().join(DB_FILE_NAME))
        .await
        .expect("the test can go on");
    let workspace = store
        .create_workspace("Acme", "")
        .await
        .expect("the test can go on")
        .id;
    let mut ids = Vec::new();
    for name in ["billing-api", "web-app"] {
        let root = dir.path().join(name);
        std::fs::create_dir(&root).expect("the test can go on");
        let new = NewProject {
            workspace_id: workspace.clone(),
            name: name.into(),
            root_path: root.display().to_string(),
            stack_hint: String::new(),
            settings: Default::default(),
        };
        ids.push(
            store
                .create_project(&new)
                .await
                .expect("the test can go on")
                .id,
        );
    }
    let change = store.create_change_set(&workspace, "Rename amount", &ids);
    let change = change.await.expect("the test can go on");
    let task = |more: &str| {
        json!({"title": "Rename it", "description": format!("Rename it. {more}"), "tags": [], "size": "s",
            "scope_paths": ["src/**"], "context_files": [], "token_estimate": 40_000,
            "acceptance_criteria": [format!("It is renamed. {more}")]})
    };
    // The key stands in a file of billing-api. The planner writes it into the task of web-app.
    let answer = json!({"title": "Rename amount", "contract": contract, "unchanged": [],
        "changes": [{"project": "billing-api", "why": "It has it.", "task": task("")},
                    {"project": "web-app", "why": "It shows it.", "task": task(more)}]});
    let result = json!({"type": "result", "subtype": "success", "is_error": false, "session_id": "s",
        "total_cost_usd": 0.01, "usage": {"input_tokens": 1, "output_tokens": 1}, "structured_output": answer});
    let runner = FakeRunner::new([FakeScript::from_text(&result.to_string())]);
    let planner = Planner::new(runner, store.clone(), dir.path());
    let planned = planner
        .plan_change_set(&change.id, |_| {})
        .await
        .expect("the test can go on");
    store
        .approve_change_set(&planned.id, planned.version)
        .await
        .expect("the test can go on");
    let task = &store.list_tasks(&ids[1]).await.expect("the test can go on")[0];
    format!("{} {:?}", task.description, task.acceptance_criteria)
}
