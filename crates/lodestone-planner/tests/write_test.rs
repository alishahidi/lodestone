//! Writing and approving a plan with the fake runner, on a real disk and database.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use lodestone_domain::plan::{Question, SizeAnswer};
use lodestone_domain::{
    DocumentKind, InstructionFile, ItemBody, JobSize, PlanDraft, Project, ProjectSettings,
};
use lodestone_planner::approve::approve;
use lodestone_planner::documents::Documents;
use lodestone_planner::run::Planner;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use lodestone_store::{ItemDraft, NewDocument, NewProject, Store, DB_FILE_NAME};
use serde_json::{json, Value};

const PLAN: &str = include_str!("../examples/plans/good.json");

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
        fs::create_dir(&root).expect("the test can be set up");
        let ws = store.create_workspace("Acme", "").await;
        let project = store
            .create_project(&NewProject {
                workspace_id: ws.expect("the test can be set up").id,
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

    fn docs(&self) -> PathBuf {
        self.dir.path().join("billing-api/.lodestone/docs")
    }

    async fn sized(&self, request: &str, size: JobSize) -> PlanDraft {
        let answer: SizeAnswer = serde_json::from_value(json!({
            "size": size, "reasons": ["One reason."], "tags": [],
            "token_estimates": {"small": 1, "medium": 2, "large": 3}
        }))
        .expect("the test can be set up");
        let draft = self
            .store
            .save_plan_draft(&self.project.id, request, &answer);
        draft.await.expect("the test can be set up")
    }

    /// A large request with its documents written.
    async fn documented(&self, request: &str) -> PlanDraft {
        let draft = self.sized(request, JobSize::Large).await;
        let runner = FakeRunner::new([answers(&documents(request))]);
        let planner = self.planner(&runner);
        let written = planner.write_documents(&self.project, &draft, |_| {});
        written.await.expect("the test can be set up").draft
    }

    async fn roadmap_version(&self) -> i64 {
        let open = Documents::new(&self.store, &self.project)
            .open(DocumentKind::Roadmap)
            .await;
        let open = open.expect("it can be read").expect("it exists");
        open.document.version
    }
}

fn answers(answer: &Value) -> FakeScript {
    let result = json!({
        "type": "result", "subtype": "success", "is_error": false, "session_id": "s",
        "structured_output": answer, "usage": {"input_tokens": 1, "output_tokens": 1}
    });
    FakeScript::from_text(&result.to_string())
}

fn documents(request: &str) -> Value {
    json!({"rules": "# Rules\nUse cents.", "prd": format!("# Goal\n{request}"),
        "architecture": "# Architecture\nOne service."})
}

fn plan() -> Value {
    serde_json::from_str(PLAN).expect("the example is JSON")
}

#[tokio::test]
async fn an_answer_changed_during_the_run_is_not_forgotten() {
    let s = Setup::new().await;
    s.sized("Invoices", JobSize::Large).await;
    let asked = Question {
        question: "Which currency?".into(),
        options: vec!["EUR".into(), "USD".into()],
        default_option: "EUR".into(),
    };
    let asked = [asked];
    let questions = s.store.save_plan_questions(&s.project.id, &asked);
    let draft = questions.await.unwrap();

    let slow = answers(&documents("Invoices")).with_delay(Duration::from_millis(300));
    let runner = FakeRunner::new([slow]);
    let planner = s.planner(&runner);
    let (written, answered) =
        tokio::join!(planner.write_documents(&s.project, &draft, |_| {}), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            s.store.answer_plan_question(&s.project.id, 0, "USD").await
        });
    answered.unwrap();
    let refused = written.unwrap_err().to_string();
    assert!(refused.contains("changed during the run"), "{refused}");
    let draft = s.store.get_plan_draft(&s.project.id).await.unwrap();
    assert_eq!(draft.unwrap().documents_at, None);
}

#[tokio::test]
async fn a_new_request_is_not_planned_with_the_goal_of_the_last_one() {
    let s = Setup::new().await;
    s.documented("Build invoices").await;
    let draft = s.sized("Fix a typo in the footer", JobSize::Small).await;
    let runner = FakeRunner::new([answers(&plan()), answers(&plan())]);
    // The example has too many tasks for a small request; only the prompt matters here.
    let planner = s.planner(&runner);
    let refused = planner.write_roadmap(&s.project, &draft, |_| {}).await;
    refused.unwrap_err();
    let prompt = &runner.specs()[0].prompt;
    assert!(prompt.contains("Use cents.") && prompt.contains("One service."));
    assert!(!prompt.contains("Build invoices"), "{prompt}");
}

#[tokio::test]
async fn the_plan_knows_the_tags_that_skills_wait_for() {
    let s = Setup::new().await;
    let draft = s.sized("Fix a typo in the footer", JobSize::Small).await;
    for (name, tags) in [("migrations", vec!["db".into()]), ("notes", vec![])] {
        let body = ItemBody::Skill {
            description: format!("Help with\n{name}"),
            tags,
            text: "Go.".into(),
            files: vec![],
        };
        let (name, used_by) = (name.into(), None);
        let draft = ItemDraft {
            name,
            used_by,
            body,
        };
        let made = s.store.create_library_item(&s.project.workspace_id, draft);
        made.await.unwrap();
    }
    let body = ItemBody::Instructions {
        file: InstructionFile::Agents,
        text: "Never write new tests.".into(),
    };
    let rules = ItemDraft {
        name: "agents".into(),
        used_by: None,
        body,
    };
    let made = s.store.create_library_item(&s.project.workspace_id, rules);
    made.await.unwrap();
    let knows = |script: FakeScript| {
        script.on_start(|spec| {
            let told = fs::read_to_string(spec.append_system_prompt_file.as_ref().unwrap());
            assert!(told.unwrap().contains("Never write new tests."));
        })
    };
    let runner = FakeRunner::new([knows(answers(&plan())), knows(answers(&plan()))]);
    // The example has too many tasks for a small request; only the prompt matters here.
    let refused = s
        .planner(&runner)
        .write_roadmap(&s.project, &draft, |_| {})
        .await;
    refused.unwrap_err();
    let file = runner.specs()[0].append_system_prompt_file.clone();
    assert!(!file.unwrap().exists(), "it goes with its run");
    let prompt = &runner.specs()[0].prompt;
    assert!(
        prompt.contains("- `db`: Help with migrations\n"),
        "{prompt}"
    );
    assert!(!prompt.contains("Help with notes"));
}

#[tokio::test]
async fn a_large_plan_needs_its_documents() {
    let s = Setup::new().await;
    let draft = s.sized("Invoices", JobSize::Large).await;
    let runner = FakeRunner::new([answers(&plan())]);
    let planner = s.planner(&runner);
    let refused = planner.write_roadmap(&s.project, &draft, |_| {}).await;
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("not written"), "{refused}");
    assert!(runner.specs().is_empty(), "tokens were spent");

    let draft = s.documented("Invoices").await;
    let written = planner.write_roadmap(&s.project, &draft, |_| {}).await;
    let version = s.roadmap_version().await;
    fs::remove_file(s.docs().join("PRD.md")).unwrap();
    let refused = approve(&s.store, &s.project, &written.unwrap(), version, None).await;
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("PRD.md"), "{refused}");
    assert!(s.store.list_tasks(&s.project.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_old_roadmap_touched_during_the_run_is_not_the_new_plan() {
    let s = Setup::new().await;
    let draft = s.documented("Invoices").await;
    let mut new = plan();
    new["milestones"][0]["title"] = json!("The new plan");
    let slow = answers(&new).with_delay(Duration::from_millis(300));
    let runner = FakeRunner::new([answers(&plan()), slow]);
    let planner = s.planner(&runner);
    let first = planner.write_roadmap(&s.project, &draft, |_| {}).await;
    let (second, ()) = tokio::join!(planner.write_roadmap(&s.project, &draft, |_| {}), async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        // A formatter: the same plan with other spaces.
        fs::write(s.docs().join("roadmap.json"), plan().to_string()).unwrap();
    });
    first.unwrap();
    let version = s.roadmap_version().await;
    // The first, the formatter's, and the new one: nothing is lost.
    assert_eq!(version, 3);
    let approved = approve(&s.store, &s.project, &second.unwrap(), version, None).await;
    approved.unwrap();
    let milestones = s.store.approved_milestones(&s.project.id).await.unwrap();
    assert_eq!(milestones[0].title, "The new plan");
}

#[tokio::test]
async fn only_the_plans_own_documents_are_approved() {
    let s = Setup::new().await;
    let other = NewDocument {
        project_id: s.project.id.clone(),
        kind: DocumentKind::Research,
        path: "research.md".into(),
    };
    s.store.save_document_version(&other, "x").await.unwrap();
    let draft = s.documented("Invoices").await;
    let runner = FakeRunner::new([answers(&plan())]);
    let planner = s.planner(&runner);
    let written = planner.write_roadmap(&s.project, &draft, |_| {}).await;
    let version = s.roadmap_version().await;
    let approved = approve(&s.store, &s.project, &written.unwrap(), version, None).await;
    approved.unwrap();
    for document in s.store.list_documents(&s.project.id).await.unwrap() {
        let ours = document.kind != DocumentKind::Research;
        assert_eq!(document.approved, ours, "{}", document.path);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_folder_that_cannot_be_written_is_found_before_the_run() {
    use std::os::unix::fs::PermissionsExt;
    let s = Setup::new().await;
    let draft = s.sized("Invoices", JobSize::Large).await;
    fs::create_dir_all(s.docs()).unwrap();
    let mode = |mode| fs::set_permissions(s.docs(), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let runner = FakeRunner::new([answers(&documents("Invoices"))]);
    let planner = s.planner(&runner);
    let refused = planner.write_documents(&s.project, &draft, |_| {}).await;
    mode(0o755);
    assert!(refused.is_err());
    assert!(runner.specs().is_empty(), "tokens were spent");
}
