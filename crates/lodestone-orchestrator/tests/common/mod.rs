//! A project in a temporary git repository, with a database and a fake Claude Code.
#![allow(dead_code)] // each test file uses its own part

#[cfg(unix)]
pub mod changes;
#[cfg(unix)]
pub mod session;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use lodestone_domain::{Project, ProjectSettings, Task, VerifyCommands};
use lodestone_planner::run::Planner;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::{NewProject, NewTask, Store, DB_FILE_NAME};
use serde_json::{json, Value};

/// Long enough for the small commands of these tests.
pub const LIMIT: Duration = Duration::from_secs(20);

pub struct Setup {
    pub store: Store,
    pub project: Project,
    pub dir: tempfile::TempDir,
}

impl Setup {
    /// The project's test command is `sh check.sh`, which passes until `broken` exists.
    pub async fn new() -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let store = Store::open(&dir.path().join(DB_FILE_NAME))
            .await
            .expect("the test can be set up");
        let root = dir.path().join("billing-api");
        std::fs::create_dir(&root).expect("the test can be set up");
        write(&root, "invoice.txt", "total\n");
        write(
            &root,
            "check.sh",
            "test ! -e broken || { echo 'broken is there'; exit 1; }\n",
        );
        git(&root, &["init", "--quiet", "--initial-branch=main"]);
        git(&root, &["config", "user.name", "Acme Developer"]);
        git(&root, &["config", "user.email", "dev@acme.example"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "--quiet", "-m", "First"]);
        let workspace = store
            .create_workspace("Acme", "")
            .await
            .expect("the test can be set up");
        let settings = ProjectSettings {
            verify: VerifyCommands {
                test: Some("sh check.sh".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let project = store
            .create_project(&NewProject {
                workspace_id: workspace.id,
                name: "billing-api".into(),
                root_path: root.display().to_string(),
                stack_hint: String::new(),
                settings,
            })
            .await
            .expect("the test can be set up");
        Self {
            store,
            project,
            dir,
        }
    }

    pub fn root(&self) -> &Path {
        Path::new(&self.project.root_path)
    }

    pub fn planner(&self, runner: &FakeRunner) -> Planner<FakeRunner> {
        Planner::new(runner.clone(), self.store.clone(), self.dir.path())
    }

    /// A task that may change `invoice.txt` and what is in `src`, with one criterion.
    pub async fn task(&self) -> Task {
        let new = NewTask {
            project_id: self.project.id.clone(),
            title: "Add a rate".into(),
            description: "Totals need a rate.".into(),
            scope_paths: vec!["invoice.txt".into(), "src/**".into()],
            acceptance_criteria: vec!["The file names the rate".into()],
            ..Default::default()
        };
        let made = self.store.create_task(&new).await;
        made.expect("the test can be set up")
    }

    pub fn worktree(&self) -> PathBuf {
        self.dir.path().join("worktrees/T")
    }
}

pub fn write(folder: &Path, file: &str, text: &str) {
    let path = folder.join(file);
    std::fs::create_dir_all(path.parent().expect("a file has a folder")).expect("it can be made");
    std::fs::write(path, text).expect("it can be written");
}

pub fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A file of the user's folder.
pub fn read(folder: &Path, file: &str) -> String {
    let text = std::fs::read_to_string(folder.join(file)).unwrap_or_default();
    text.trim().to_owned()
}

/// The files of the user's folder that are not committed.
pub fn changed(folder: &Path) -> String {
    let status = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .current_dir(folder)
        .output();
    let status = String::from_utf8(status.expect("git runs").stdout).expect("the names are text");
    let names = status.lines().filter_map(|l| l.get(3..));
    names.collect::<Vec<_>>().join("\n")
}

/// A run that ends with this result.
pub fn ends_with(mut fields: Value) -> FakeScript {
    fields["type"] = json!("result");
    fields["session_id"] = json!("s");
    fields["total_cost_usd"] = json!(0.01);
    fields["usage"] = json!({"input_tokens": 10, "output_tokens": 5});
    FakeScript::from_text(&fields.to_string())
}

/// A session that changes files and ends with a summary.
pub fn works(change: impl Fn(&Path) + Send + Sync + 'static) -> FakeScript {
    let result = json!({"subtype": "success", "is_error": false, "result": "Added the rate."});
    ends_with(result).on_start(move |spec| change(&spec.cwd))
}

/// A reviewer that judges the one criterion.
pub fn review(met: bool, reason: &str) -> FakeScript {
    let answer = json!({"criteria": [{"number": 1, "met": met, "reason": reason}]});
    ends_with(json!({"subtype": "success", "is_error": false, "structured_output": answer}))
}

/// Writes an executable script. `cp` writes the final file: one that is still open for writing in
/// a program another test starts cannot be run ("Text file busy").
#[cfg(unix)]
pub fn write_program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    let draft = path.with_extension("draft");
    std::fs::write(&draft, text).expect("the test can be set up");
    let copied = Command::new("cp").arg(&draft).arg(path).status();
    assert!(copied.expect("the test can be set up").success());
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("the test can be set up");
}
