//! What the Budget screens show, read from a real database.

use jiff::{ToSpan, ZonedDateTime};
use lodestone_budget::{project_budget, today, workspace_budget};
use lodestone_domain::{BudgetScope, Project, ProjectSettings, RunKind, TaskStatus, Usage};
use lodestone_store::{NewProject, NewRun, NewTask, Store, DB_FILE_NAME};

async fn project(store: &Store, workspace_id: &str, name: &str) -> Project {
    let new = NewProject {
        workspace_id: workspace_id.into(),
        name: name.into(),
        root_path: format!("/tmp/{workspace_id}/{name}/{}", lodestone_store::new_id()),
        stack_hint: String::new(),
        settings: ProjectSettings::default(),
    };
    let made = store.create_project(&new).await;
    made.expect("the test can be set up")
}

/// A task that used `tokens`, and as many again from the cache.
async fn task(store: &Store, project: &Project, title: &str, tokens: i64) -> (String, String) {
    let new = NewTask {
        project_id: project.id.clone(),
        title: title.into(),
        token_estimate: 100,
        ..Default::default()
    };
    let task = store.create_task(&new).await;
    let task = task.expect("the test can be set up");
    let new = NewRun {
        project_id: project.id.clone(),
        task_id: Some(task.id.clone()),
        kind: RunKind::Execute,
        model: "opus".into(),
        log_path: None,
        packet: None,
    };
    let run = store.create_run(&new).await;
    let usage = Usage {
        output_tokens: tokens,
        cache_read_tokens: tokens,
        cost_usd: 0.25,
        ..Default::default()
    };
    let run = run.expect("the test can be set up").id;
    let set = store.set_run_usage(&run, &usage).await;
    set.expect("the test can be set up");
    (task.id, task.key)
}

#[tokio::test]
async fn a_workspace_shows_its_own_use_and_the_day_of_the_computer() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join(DB_FILE_NAME)).await.unwrap();
    let ours = store.create_workspace("Acme", "").await.unwrap().id;
    let other = store.create_workspace("Side", "").await.unwrap().id;
    let api = project(&store, &ours, "billing-api").await;
    let web = project(&store, &ours, "web-app").await;
    let elsewhere = project(&store, &other, "garden").await;
    let (finished, _) = task(&store, &api, "Done", 500).await;
    let (_, small) = task(&store, &api, "Small", 100).await;
    task(&store, &web, "Big, without a limit", 1_000).await;
    task(&store, &elsewhere, "Elsewhere", 4_000).await;
    for status in [
        TaskStatus::Ready,
        TaskStatus::InProgress,
        TaskStatus::Verifying,
        TaskStatus::Done,
    ] {
        let set = store.set_task_status(&finished, status, None).await;
        set.unwrap();
    }
    for (scope, id, tokens) in [
        (BudgetScope::Daily, None, 12_000),
        (BudgetScope::Project, Some(&api.id), 1_000),
        (BudgetScope::Task, Some(&api.id), 200),
    ] {
        let set = store.set_limit(scope, id.map(String::as_str), Some(tokens));
        set.await.unwrap();
    }

    // Reads from the cache count for a tenth.
    let budget = workspace_budget(&store, &ours, &ZonedDateTime::now())
        .await
        .unwrap();
    assert_eq!(budget.today, 1_760);
    assert_eq!((budget.cache_reads, budget.cache_counted), (1_600, 160));
    assert!((budget.cost_today - 0.75).abs() < 1e-9);
    let rows: Vec<_> = budget
        .limits
        .iter()
        .map(|r| {
            let percent = r.limit.as_ref().map(|l| l.percent);
            (r.scope, r.name.as_deref(), r.used, percent)
        })
        .collect();
    let expected = [
        (BudgetScope::Daily, None, 6_160, Some(51)),
        (BudgetScope::Workspace, None, 1_760, None),
        (BudgetScope::Project, Some("billing-api"), 660, Some(66)),
        (BudgetScope::Project, Some("web-app"), 1_100, None),
        (BudgetScope::Task, Some(small.as_str()), 110, Some(55)),
    ];
    assert_eq!(rows, expected);
    assert_eq!(budget.limits[4].scope_id.as_ref(), Some(&api.id));
    assert_eq!(budget.by_model.days.len(), 14);
    assert_eq!(budget.by_model.days[13].tokens, [1_760]);
    assert_eq!(budget.by_project.days[13].tokens, [660, 1_100]);

    let budget = project_budget(&store, &api.id, &ZonedDateTime::now())
        .await
        .unwrap();
    let rows: Vec<_> = budget
        .limits
        .iter()
        .map(|r| (r.scope, r.used, r.limit.as_ref().map(|l| l.percent)))
        .collect();
    let expected = [
        (BudgetScope::Daily, 6_160, Some(51)),
        (BudgetScope::Workspace, 1_760, None),
        (BudgetScope::Project, 660, Some(66)),
        (BudgetScope::Task, 110, Some(55)),
    ];
    assert_eq!(rows, expected);
    assert_eq!(budget.limits[3].name.as_deref(), Some(small.as_str()));
    assert_eq!(budget.by_model.days[13].tokens, [660]);
    // The finished one used 550 tokens, and 100 were planned.
    let expensive: Vec<_> = budget
        .expensive
        .iter()
        .map(|t| (t.title.as_str(), t.tokens, t.over_estimate))
        .collect();
    assert_eq!(expensive, [("Done", 550, true), ("Small", 110, false)]);

    let day = today(&store, &ZonedDateTime::now()).await.unwrap();
    assert_eq!(day.used, 6_160);
    assert_eq!(day.limit.map(|l| l.percent), Some(51));
    let gone = workspace_budget(&store, "gone", &ZonedDateTime::now()).await;
    assert!(gone.is_err());
}

#[tokio::test]
async fn projects_with_the_same_name_can_be_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join(DB_FILE_NAME)).await.unwrap();
    let ws = store.create_workspace("Acme", "").await.unwrap().id;
    let mut expected = Vec::new();
    for _ in 0..2 {
        let made = project(&store, &ws, "api").await;
        expected.push(format!("api ({})", made.key_prefix));
    }
    let budget = workspace_budget(&store, &ws, &ZonedDateTime::now())
        .await
        .unwrap();
    let mut names: Vec<_> = budget.limits.into_iter().filter_map(|l| l.name).collect();
    names.sort();
    expected.sort();
    assert_eq!(names, expected);
}

#[tokio::test]
async fn an_earlier_day_and_an_earlier_month_do_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join(DB_FILE_NAME)).await.unwrap();
    let ws = store.create_workspace("Acme", "").await.unwrap().id;
    let api = project(&store, &ws, "billing-api").await;
    let now = ZonedDateTime::now();
    task(&store, &api, "Now", 100).await;
    let at = |when| {
        let (store, ws) = (&store, &ws);
        async move {
            let budget = workspace_budget(store, ws, &when).await.unwrap();
            let used = budget.limits.iter().map(|l| l.used).collect::<Vec<_>>();
            (budget.today, used[0], used[1], used[2])
        }
    };
    assert_eq!(at(now.clone()).await, (110, 110, 110, 110));
    let tomorrow = now.checked_add(1.day()).unwrap();
    let month = if tomorrow.month() == now.month() {
        110
    } else {
        0
    };
    assert_eq!(at(tomorrow).await, (0, 0, month, month));
    assert_eq!(at(now.checked_add(1.month()).unwrap()).await, (0, 0, 0, 0));
}

#[tokio::test]
async fn what_is_planned_already_is_the_rest_of_the_open_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join(DB_FILE_NAME)).await.unwrap();
    let ws = store.create_workspace("Acme", "").await.unwrap().id;
    let api = project(&store, &ws, "billing-api").await;
    // Each is estimated at 100 tokens. Reads from the cache count for a tenth.
    task(&store, &api, "Not begun", 0).await;
    task(&store, &api, "Partly done", 50).await;
    task(&store, &api, "Over its estimate", 500).await;
    let (left_out, _) = task(&store, &api, "Left out", 0).await;
    let skipped = store.set_task_status(&left_out, TaskStatus::Skipped, None);
    skipped.await.unwrap();
    let budget = project_budget(&store, &api.id, &ZonedDateTime::now()).await;
    assert_eq!(budget.unwrap().planned, 100 + 45);
}
