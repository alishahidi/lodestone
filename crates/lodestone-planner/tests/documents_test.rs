//! The plan's files on a real disk and database: nothing a person wrote may be lost.

use std::fs;
use std::path::PathBuf;

use lodestone_domain::{DocumentKind, Project, ProjectSettings};
use lodestone_planner::documents::{DocumentError, Documents};
use lodestone_planner::files::FileError;
use lodestone_store::{NewProject, Store, DB_FILE_NAME};

const PRD: DocumentKind = DocumentKind::Prd;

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

    fn documents(&self) -> Documents<'_> {
        Documents::new(&self.store, &self.project)
    }

    fn docs(&self) -> PathBuf {
        self.dir.path().join("billing-api/.lodestone/docs")
    }

    fn on_disk(&self) -> String {
        fs::read_to_string(self.docs().join("PRD.md")).expect("the document is there")
    }

    /// Every version of the PRD, oldest first.
    async fn history(&self) -> Vec<String> {
        let open = self.documents().open(PRD).await;
        let id = open
            .expect("it can be read")
            .expect("it exists")
            .document
            .id;
        let versions = self.store.list_document_versions(&id).await;
        let versions = versions.expect("it can be read");
        versions.into_iter().rev().map(|v| v.content).collect()
    }
}

#[tokio::test]
async fn a_document_is_written_to_the_project() {
    let s = Setup::new().await;
    assert_eq!(s.documents().open(PRD).await.unwrap(), None);
    // Looking leaves no traces in the project.
    assert!(!s.docs().exists());

    assert!(s.documents().replace(PRD, "one", None).await.unwrap());
    assert_eq!(s.on_disk(), "one");
    let open = s.documents().open(PRD).await.unwrap().unwrap();
    assert_eq!(open.content.as_deref(), Some("one"));
    assert_eq!(open.document.path, ".lodestone/docs/PRD.md");
    assert_eq!(fs::read_dir(s.docs()).unwrap().count(), 1);
}

#[tokio::test]
async fn an_edit_outside_lodestone_becomes_a_version() {
    let s = Setup::new().await;
    // Even the very first one, which Lodestone did not write.
    fs::create_dir_all(s.docs()).unwrap();
    fs::write(s.docs().join("PRD.md"), "mine").unwrap();
    let seen = s.documents().open(PRD).await.unwrap().unwrap().content;
    assert!(s
        .documents()
        .replace(PRD, "new", seen.as_deref())
        .await
        .unwrap());
    fs::write(s.docs().join("PRD.md"), "edited").unwrap();
    assert_eq!(s.history().await, ["mine", "new", "edited"]);
    assert_eq!(s.on_disk(), "edited");
}

#[tokio::test]
async fn a_file_changed_during_the_run_stays() {
    let s = Setup::new().await;
    s.documents().replace(PRD, "one", None).await.unwrap();
    fs::write(s.docs().join("PRD.md"), "mine").unwrap();
    let written = s.documents().replace(PRD, "two", Some("one")).await;
    assert!(!written.unwrap());
    assert_eq!(s.on_disk(), "mine");
    assert_eq!(s.history().await, ["one", "mine", "two", "mine"]);
    // Also one that was made while there was none.
    let rules = s.docs().join("RULES.md");
    fs::write(&rules, "mine").unwrap();
    let documents = s.documents();
    let written = documents.replace(DocumentKind::Rules, "new", None).await;
    assert!(!written.unwrap());
    assert_eq!(fs::read_to_string(rules).unwrap(), "mine");
}

#[tokio::test]
async fn saving_needs_the_version_that_was_edited() {
    let s = Setup::new().await;
    s.documents().replace(PRD, "one", None).await.unwrap();
    let saved = s.documents().save(PRD, "two", 1).await.unwrap();
    assert_eq!((saved.version, s.on_disk().as_str()), (2, "two"));

    fs::write(s.docs().join("PRD.md"), "from an editor").unwrap();
    let refused = s.documents().save(PRD, "three", 2).await;
    assert!(matches!(refused, Err(DocumentError::Changed { .. })));
    assert_eq!(s.on_disk(), "from an editor");
    s.documents().save(PRD, "three", 3).await.unwrap();
    assert_eq!(s.history().await, ["one", "two", "from an editor", "three"]);
}

#[tokio::test]
async fn a_deleted_file_can_be_brought_back() {
    let s = Setup::new().await;
    s.documents().replace(PRD, "one", None).await.unwrap();
    fs::remove_dir_all(s.docs()).unwrap();
    let open = s.documents().open(PRD).await.unwrap().unwrap();
    assert_eq!((open.document.version, open.content), (1, None));
    s.documents().save(PRD, "one", 1).await.unwrap();
    assert_eq!(s.on_disk(), "one");
    assert_eq!(s.history().await, ["one"]);
}

#[tokio::test]
async fn only_the_plans_documents_have_a_file() {
    let s = Setup::new().await;
    let refused = s.documents().save(DocumentKind::Research, "x", 0).await;
    assert!(matches!(refused, Err(DocumentError::NotInPlan(_))));
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_never_leads_out_of_the_project() {
    use std::os::unix::fs::symlink;
    let s = Setup::new().await;
    let outside = s.dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("PRD.md"), "secret").unwrap();
    fs::create_dir(s.docs().parent().unwrap()).unwrap();

    symlink(&outside, s.docs()).unwrap();
    let refused = s.documents().replace(PRD, "x", None).await;
    assert!(matches!(
        refused,
        Err(DocumentError::File(FileError::NotPlain(_)))
    ));
    fs::remove_file(s.docs()).unwrap();
    fs::create_dir(s.docs()).unwrap();
    symlink(outside.join("PRD.md"), s.docs().join("PRD.md")).unwrap();
    let refused = s.documents().open(PRD).await;
    assert!(matches!(
        refused,
        Err(DocumentError::File(FileError::NotPlain(_)))
    ));
    assert_eq!(
        fs::read_to_string(outside.join("PRD.md")).unwrap(),
        "secret"
    );
}

#[tokio::test]
async fn a_text_that_could_not_be_read_again_is_not_saved() {
    let s = Setup::new().await;
    s.documents().save(PRD, "one", 0).await.unwrap();
    let refused = s
        .documents()
        .save(PRD, &"x".repeat(1024 * 1024 + 1), 1)
        .await;
    assert!(refused
        .unwrap_err()
        .to_string()
        .contains("larger than 1 MB"));
    assert_eq!(s.history().await, ["one"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_one_of_two_saves_at_the_same_time_wins() {
    let s = Setup::new().await;
    s.documents().save(PRD, "0", 0).await.unwrap();
    for version in 1..=30 {
        let (a, b) = (format!("a{version}"), format!("b{version}"));
        let (first, second) = (s.documents(), s.documents());
        let (a, b) = tokio::join!(first.save(PRD, &a, version), second.save(PRD, &b, version));
        assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reading_during_a_save_makes_no_versions() {
    let s = Setup::new().await;
    s.documents().save(PRD, "0", 0).await.unwrap();
    let (store, project) = (s.store.clone(), s.project.clone());
    let reader = tokio::spawn(async move {
        loop {
            Documents::new(&store, &project).open(PRD).await.unwrap();
        }
    });
    for version in 1..=60 {
        let text = version.to_string();
        s.documents().save(PRD, &text, version).await.unwrap();
    }
    reader.abort();
    assert_eq!(s.history().await.len(), 61);
}
