//! The commands on a real database, called the way Tauri calls them.

#[cfg(unix)]
#[path = "../../../crates/lodestone-runner/tests/common/mod.rs"]
mod common;

use std::path::Path;

use lodestone_app_lib::commands::{health, project, settings, workspace};
use lodestone_app_lib::error::AppError;
use lodestone_app_lib::state::AppState;
use lodestone_domain::{Project, ProjectSettings};
use lodestone_store::Store;
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Manager, State};

/// An app with an empty database in a temporary folder.
struct TestApp {
    app: App<MockRuntime>,
    dir: tempfile::TempDir,
}

impl TestApp {
    async fn new() -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let store = Store::open(&dir.path().join("test.db"))
            .await
            .expect("the test can be set up");
        let app = mock_app();
        app.manage(AppState::new(store, dir.path().to_path_buf()));
        Self { app, dir }
    }

    fn state(&self) -> State<'_, AppState> {
        self.app.state()
    }

    async fn workspace(&self, name: &str) -> String {
        let ws = workspace::workspace_create(self.state(), name.into(), String::new());
        ws.await.expect("the test can be set up").id
    }

    async fn add(&self, ws: &str, name: &str, folder: &Path) -> Result<Project, AppError> {
        let input = project::CreateProjectInput {
            workspace_id: ws.into(),
            name: name.into(),
            root_path: folder.display().to_string(),
            stack_hint: String::new(),
        };
        project::project_create(self.state(), input).await
    }

    fn folder(&self, name: &str) -> std::path::PathBuf {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(&path).expect("the test can be set up");
        path
    }

    #[cfg(unix)]
    fn program(&self, name: &str, body: &str) -> String {
        let path = self.dir.path().join(name);
        common::write_program(&path, &format!("#!/bin/sh\n{body}\n"));
        path.display().to_string()
    }
}

#[tokio::test]
async fn a_project_needs_a_real_folder_of_its_own() {
    let t = TestApp::new().await;
    let ws = t.workspace("Acme").await;
    let folder = t.folder("billing-api");

    let made = t.add(&ws, "", &folder).await.unwrap();
    assert_eq!(made.name, "billing-api");

    let file = t.dir.path().join("file");
    std::fs::write(&file, "").unwrap();
    for bad in [Path::new("relative"), Path::new("/no/such/folder"), &file] {
        assert_eq!(t.add(&ws, "x", bad).await.unwrap_err().code, "invalid");
    }
    if cfg!(unix) {
        let disk = t.add(&ws, "x", Path::new("/")).await.unwrap_err();
        assert!(disk.message.contains("whole disk"));
    }
}

#[tokio::test]
async fn one_folder_is_one_project_however_it_is_written() {
    let t = TestApp::new().await;
    let ws = t.workspace("Acme").await;
    let other = t.workspace("Other").await;
    let folder = t.folder("billing-api");
    t.add(&ws, "billing", &folder).await.unwrap();

    let mut spellings = vec![
        folder.clone(),
        folder.join(""),
        folder.join("../billing-api"),
    ];
    #[cfg(unix)]
    {
        let link = t.dir.path().join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        spellings.push(link);
    }
    for path in spellings {
        let err = t.add(&other, "again", &path).await.unwrap_err();
        assert_eq!(err.code, "invalid");
        assert!(err.message.contains("billing"), "{}", err.message);
    }
}

#[tokio::test]
async fn a_missing_workspace_is_not_an_empty_one() {
    let t = TestApp::new().await;
    let err = project::project_list(t.state(), "gone".into()).await;
    assert_eq!(err.unwrap_err().code, "not_found");
    let ws = t.workspace("Acme").await;
    assert!(project::project_list(t.state(), ws)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn deleting_a_project_leaves_its_folder() {
    let t = TestApp::new().await;
    let ws = t.workspace("Acme").await;
    let folder = t.folder("billing-api");
    std::fs::write(folder.join("precious"), "work").unwrap();
    let p = t.add(&ws, "", &folder).await.unwrap();
    project::project_delete(t.state(), p.id.clone())
        .await
        .unwrap();
    assert!(project::project_get(t.state(), p.id).await.is_err());
    workspace::workspace_delete(t.state(), ws).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(folder.join("precious")).unwrap(),
        "work"
    );
}

#[tokio::test]
async fn a_project_gets_a_task_prefix_that_can_be_edited() {
    let t = TestApp::new().await;
    let ws = t.workspace("Acme").await;
    let p = t.add(&ws, "", &t.folder("billing-api")).await.unwrap();
    assert_eq!(p.key_prefix, "BIL");
    let edit = |prefix: &str| {
        let (name, stack) = (p.name.clone(), p.stack_hint.clone());
        project::project_update(t.state(), p.id.clone(), name, stack, prefix.into())
    };
    assert_eq!(edit("pay").await.unwrap().key_prefix, "PAY");
    assert_eq!(edit("no good").await.unwrap_err().code, "invalid");
}

#[tokio::test]
async fn settings_that_make_no_sense_are_refused() {
    let t = TestApp::new().await;
    let ws = t.workspace("Acme").await;
    let p = t.add(&ws, "", &t.folder("a")).await.unwrap();
    let bad = ProjectSettings {
        max_attempts: 0,
        ..Default::default()
    };
    let err = project::project_update_settings(t.state(), p.id, bad).await;
    assert_eq!(err.unwrap_err().code, "invalid");
}

#[tokio::test]
async fn the_theme_is_saved() {
    let t = TestApp::new().await;
    let theme = |s: settings::AppSettings| s.theme;
    assert_eq!(
        theme(settings::settings_get_app(t.state()).await.unwrap()),
        settings::Theme::Dark
    );
    settings::settings_set_theme(t.state(), settings::Theme::Light)
        .await
        .unwrap();
    assert_eq!(
        theme(settings::settings_get_app(t.state()).await.unwrap()),
        settings::Theme::Light
    );
}

#[cfg(unix)]
#[tokio::test]
async fn only_a_full_path_to_a_program_can_be_the_claude_path() {
    let t = TestApp::new().await;
    let text = t.dir.path().join("notes.txt");
    std::fs::write(&text, "").unwrap();
    for bad in ["bin/claude", "/no/such/claude", &text.display().to_string()] {
        let err = health::settings_set_claude_path(t.state(), Some(bad.into())).await;
        assert_eq!(err.unwrap_err().code, "invalid", "{bad}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn ready_needs_a_signed_in_claude_at_the_chosen_path() {
    let t = TestApp::new().await;
    let answer = |signed_in: bool| {
        format!(
            r#"case "$1" in --version) echo "2.1.353 (Claude Code)";; auth) echo '{{"loggedIn":{signed_in}}}';; esac"#
        )
    };
    let claude = t.program("claude", &answer(true));
    health::settings_set_claude_path(t.state(), Some(format!(" {claude} ")))
        .await
        .unwrap();
    let report = health::health_check(t.state()).await.unwrap();
    assert_eq!(report.claude.path.as_deref(), Some(claude.as_str()));
    assert_eq!(report.claude.version.as_deref(), Some("2.1.353"));
    assert_eq!(report.ready, report.git.found, "{report:?}");

    t.program("claude", &answer(false));
    let report = health::health_check(t.state()).await.unwrap();
    assert!(!report.ready);
    assert_eq!(report.claude.problem, None);

    // Gone: say so, and never run another claude in its place.
    std::fs::remove_file(&claude).unwrap();
    let report = health::health_check(t.state()).await.unwrap();
    assert!(!report.claude.found && !report.ready);
    assert!(report.claude.problem.unwrap().contains(&claude));
}
