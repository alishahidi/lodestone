//! A change set in three projects: `shared-lib` gives something to `billing-api` and `web-app`.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lodestone_domain::{
    ChangePlan, ChangeSet, LinkDraft, LinkKind, PartPlan, PlannedChange, Project, Task, TaskSize,
};
use lodestone_git::Git;
use lodestone_orchestrator::run::{TaskError, TaskLoop};
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_runner::RunSpec;
use lodestone_store::{NewProject, Store};

use super::{git, review, works, write, Setup, LIMIT};

pub struct Three {
    pub setup: Setup,
    pub scheduler: Scheduler,
    pub lib: Project,
    pub billing: Project,
    pub web: Project,
    pub change: ChangeSet,
}

impl Three {
    /// Approved and trusted, and not started.
    pub async fn new() -> Self {
        Self::trusting(&["shared-lib", "billing-api", "web-app"]).await
    }

    /// The same, when the user trusts only these projects.
    pub async fn trusting(names: &[&str]) -> Self {
        let setup = Setup::new().await;
        let lib = beside(&setup, "shared-lib").await;
        let web = beside(&setup, "web-app").await;
        let billing = setup.project.clone();
        let store = &setup.store;
        for to in [&billing, &web] {
            let draft = LinkDraft {
                from_id: lib.id.clone(),
                to_id: to.id.clone(),
                kind: LinkKind::Library,
                title: "@acme/invoices".into(),
                note: String::new(),
                task_ids: vec![],
            };
            store.create_link(draft).await.expect("it is linked");
        }
        let ids = [&lib, &billing, &web].map(|p| p.id.clone());
        for project in [&lib, &billing, &web] {
            if names.contains(&project.name.as_str()) {
                let trust = store.trust_project(&project.id).await;
                trust.expect("it is trusted");
            }
        }
        let change = store
            .create_change_set(&billing.workspace_id, "Rename amount", &ids)
            .await
            .expect("it is described");
        let part = |project_id: String| PlannedChange {
            project_id,
            why: "It has the field.".into(),
            plan: Some(part()),
        };
        let plan = ChangePlan {
            title: "Rename amount".into(),
            contract: "The field is `amountMinor`.".into(),
            parts: ids.into_iter().map(part).collect(),
        };
        let planned = store.save_change_plan(&change.id, &plan).await;
        let planned = planned.expect("it is planned");
        let change = store
            .approve_change_set(&planned.id, planned.version)
            .await
            .expect("it is approved");
        Self {
            scheduler: Scheduler::new(store.clone()),
            lib: store.get_project(&lib.id).await.expect("it is there"),
            billing: store.get_project(&billing.id).await.expect("it is there"),
            web: store.get_project(&web.id).await.expect("it is there"),
            change,
            setup,
        }
    }

    pub fn store(&self) -> &Store {
        &self.setup.store
    }

    pub fn tasks(&self, runner: &FakeRunner) -> TaskLoop<FakeRunner, Git> {
        TaskLoop::new(self.setup.planner(runner), Git).with_limit(LIMIT)
    }

    pub async fn start(&self, runner: &FakeRunner) -> Result<(), TaskError> {
        let tasks = self.tasks(runner);
        self.scheduler
            .start_change(&tasks, &self.change.id, |_| |_| {})
            .await
    }

    /// The task of the change set in a project, as it is now.
    pub async fn task_in(&self, project: &Project) -> Task {
        let parts = &self.change.parts;
        let part = parts.iter().find(|p| p.project_id == project.id);
        let id = &part
            .expect("it has a part")
            .task
            .as_ref()
            .expect("a task")
            .id;
        self.store().get_task(id).await.expect("it is there")
    }

    pub async fn project(&self, project: &Project) -> Project {
        let found = self.store().get_project(&project.id).await;
        found.expect("it is there")
    }

    /// Waits until nothing works on a project any more.
    pub async fn ended(&self, project: &Project) -> Project {
        let limit = Duration::from_secs(30);
        let ended = self.scheduler.wait(&project.id, limit).await;
        assert!(ended, "the work on {} ends", project.name);
        self.project(project).await
    }

    /// Waits until a project says that it waits for another one.
    pub async fn waits(&self, project: &Project) -> String {
        for _ in 0..1_000 {
            let reason = self.project(project).await.status_reason;
            if let Some(reason) = reason.filter(|r| r.starts_with("Waits for")) {
                return reason;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{} waits for nothing", project.name);
    }

    pub async fn branch(&self) -> String {
        let task = self.task_in(&self.lib).await;
        let name = self.store().branch_for_task(&task).await;
        name.expect("it has a branch")
    }
}

/// Another project in the same workspace, beside the first one.
async fn beside(setup: &Setup, name: &str) -> Project {
    let root = setup.dir.path().join(name);
    std::fs::create_dir(&root).expect("the test can be set up");
    write(&root, "invoice.txt", "total\n");
    write(&root, "check.sh", "true\n");
    git(&root, &["init", "--quiet", "--initial-branch=main"]);
    git(&root, &["config", "user.name", "Acme Developer"]);
    git(&root, &["config", "user.email", "dev@acme.example"]);
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "First"]);
    let new = NewProject {
        workspace_id: setup.project.workspace_id.clone(),
        name: name.into(),
        root_path: root.display().to_string(),
        stack_hint: String::new(),
        settings: setup.project.settings.clone(),
    };
    let made = setup.store.create_project(&new).await;
    made.expect("the test can be set up")
}

fn part() -> PartPlan {
    PartPlan {
        title: "Rename the field".into(),
        description: "Rename it everywhere.".into(),
        tags: vec![],
        size: TaskSize::S,
        scope_paths: vec!["invoice.txt".into()],
        context_files: vec![],
        acceptance_criteria: vec!["No `amount` is left.".into()],
        token_estimate: 40_000,
    }
}

/// The project whose worktree this is, by the id in its path.
pub fn is_in(folder: &Path, project: &Project) -> bool {
    folder
        .components()
        .any(|c| c.as_os_str() == project.id.as_str())
}

/// Does every task as it should be, and notes in which project each session worked.
pub fn does(order: &Arc<Mutex<Vec<String>>>) -> impl Fn(&RunSpec) -> FakeScript + Send + Sync {
    let order = Arc::clone(order);
    move |spec| {
        if spec.json_schema.is_some() {
            return review(true, "Yes.");
        }
        let project = spec.cwd.parent().and_then(Path::file_name);
        let project = project.unwrap_or_default().to_string_lossy().into_owned();
        order.lock().expect("no test failed").push(project);
        works(|p| write(p, "invoice.txt", "totalMinor\n"))
    }
}
