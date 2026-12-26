//! What becomes of messages and links in the database.

use lodestone_domain::{
    Addition, CheckpointKind, Confidence, FoundDraft, GoBack, InboxKind, LinkDraft, LinkKind,
    Material, MaterialContent, ProposalDraft, ProposalState, RunKind,
};
use lodestone_store::{
    now_ms, NewCheckpoint, NewDrop, NewProject, NewRun, NewTask, Store, TaskReturn,
};

struct Setup {
    store: Store,
    _dir: tempfile::TempDir,
    workspace: String,
    billing: String,
    web: String,
}

async fn set_up() -> Setup {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let store = Store::open(&dir.path().join("a.db"))
        .await
        .expect("the test can be set up");
    let workspace = store
        .create_workspace("Acme", "")
        .await
        .expect("the test can be set up")
        .id;
    let mut ids = vec![];
    for name in ["billing-api", "web-app"] {
        let new = NewProject {
            workspace_id: workspace.clone(),
            name: name.into(),
            root_path: format!("/tmp/acme/{name}"),
            stack_hint: String::new(),
            settings: Default::default(),
        };
        ids.push(
            store
                .create_project(&new)
                .await
                .expect("the test can be set up")
                .id,
        );
    }
    Setup {
        store,
        _dir: dir,
        workspace,
        web: ids.remove(1),
        billing: ids.remove(0),
    }
}

impl Setup {
    fn link(&self, kind: LinkKind, title: &str) -> LinkDraft {
        LinkDraft {
            from_id: self.billing.clone(),
            to_id: self.web.clone(),
            kind,
            title: title.into(),
            note: String::new(),
            task_ids: vec![],
        }
    }

    async fn task(&self, project: &str) -> String {
        let new = NewTask {
            project_id: project.into(),
            title: "Rename the amount".into(),
            ..Default::default()
        };
        self.store
            .create_task(&new)
            .await
            .expect("the test can be set up")
            .id
    }

    async fn texts(&self) -> Vec<String> {
        let all = self
            .store
            .messages_for(&self.web)
            .await
            .expect("the test can be set up");
        all.into_iter().map(|m| m.text).collect()
    }

    /// Something that was dropped, with one link that is proposed.
    async fn drops(&self, title: &str, note: &str) -> String {
        let proposal = ProposalDraft {
            title: title.into(),
            adds: Addition::Link {
                from_id: self.billing.clone(),
                to_id: self.web.clone(),
                link: LinkKind::Api,
                note: note.into(),
            },
            edits: vec![],
            removes: vec![],
            excerpt: "x".into(),
            place: "notes.md".into(),
            is_quoted: true,
            confidence: Confidence::High,
            question: String::new(),
            overlap: None,
        };
        let new = NewDrop {
            kind: InboxKind::Dropped,
            name: "Notes".into(),
            material: vec![Material {
                name: "notes.md".into(),
                content: MaterialContent::Text("x".into()),
            }],
            notes: vec![],
        };
        let id = self
            .store
            .add_drop(&self.workspace, &new)
            .await
            .expect("the test can be set up")
            .id;
        self.store
            .save_proposals(&id, &[proposal], &[])
            .await
            .expect("the test can be set up");
        id
    }

    /// Applies a drop with one link.
    async fn drops_link(&self, title: &str, note: &str) {
        let id = self.drops(title, note).await;
        self.store
            .accept_open_proposals(&id)
            .await
            .expect("the test can be set up");
        let stamp = self
            .store
            .review_drop(&id)
            .await
            .expect("the test can be set up")
            .stamp;
        self.store
            .apply_drop(&id, &stamp)
            .await
            .expect("the test can be set up");
    }
}

#[tokio::test]
async fn going_back_brings_back_the_message_that_was_true_at_the_checkpoint() {
    let s = set_up().await;
    let draft = s.link(LinkKind::Api, "Invoices");
    s.store.create_link(draft).await.unwrap();
    let task = s.task(&s.billing).await;
    let run = NewRun {
        project_id: s.billing.clone(),
        task_id: Some(task.clone()),
        kind: RunKind::Execute,
        model: "sonnet".into(),
        log_path: None,
        packet: None,
    };
    let run = s.store.create_run(&run).await.unwrap();
    // The work before the checkpoint renamed a field, and said so.
    let renamed = "amount became amountMinor.";
    s.store.leave_message(&task, &s.web, renamed).await.unwrap();
    let pause = || tokio::time::sleep(std::time::Duration::from_millis(5));
    pause().await;
    let checkpoint = NewCheckpoint {
        task_id: task.clone(),
        run_id: run.id,
        kind: CheckpointKind::Edit,
        attempt: 1,
        commit_sha: "abc".into(),
        call: Some("one".into()),
        message: None,
        files: vec![],
        created_at: now_ms(),
    };
    let checkpoint = s.store.add_checkpoint(&checkpoint).await.unwrap();
    pause().await;
    // The work after it dropped another field, so the session said all of it again, as it is told to.
    let both = "amount became amountMinor, and currency is gone.";
    s.store.leave_message(&task, &s.web, both).await.unwrap();
    let back = TaskReturn {
        task_id: task.clone(),
        checkpoint_id: checkpoint.id,
        how: GoBack::Fork,
        known_sha: "def".into(),
        from_sha: "def".into(),
        created_at: now_ms(),
        put_back: false,
    };
    s.store.begin_return(&back, None).await.unwrap();
    assert_eq!(s.texts().await, [renamed]);
}

#[tokio::test]
async fn a_message_that_a_task_was_told_is_not_forgotten_when_newer_words_come() {
    let s = set_up().await;
    let draft = s.link(LinkKind::Api, "Invoices");
    s.store.create_link(draft).await.unwrap();
    let (from, reader) = (s.task(&s.billing).await, s.task(&s.web).await);
    let first = "amount became amountMinor.";
    s.store.leave_message(&from, &s.web, first).await.unwrap();
    // The user passes it on to a running task, as `Scheduler::pass_on` keeps it.
    let id = s.store.messages_for(&s.web).await.unwrap().remove(0).id;
    s.store.messages_told(&[id], &reader).await.unwrap();
    s.store
        .leave_message(&from, &s.web, "amount became total.")
        .await
        .unwrap();
    let all = s.store.messages_for(&s.web).await.unwrap();
    let told: Vec<_> = all
        .iter()
        .filter(|m| m.readers.iter().any(|t| t.id == reader))
        .map(|m| m.text.as_str())
        .collect();
    assert_eq!(told, [first]);
}

#[tokio::test]
async fn a_link_about_a_longer_name_does_not_hide_a_suggestion() {
    let s = set_up().await;
    let draft = s.link(LinkKind::Library, "@acme/ui-icons");
    s.store.create_link(draft).await.unwrap();
    let found = FoundDraft {
        from_id: s.billing.clone(),
        to_id: s.web.clone(),
        kind: LinkKind::Library,
        key: "@acme/ui".into(),
        title: "@acme/ui".into(),
        why: "web-app uses @acme/ui in package.json.".into(),
        confidence: Confidence::High,
    };
    s.store
        .save_found_links(&s.workspace, &[found], &[])
        .await
        .unwrap();
    let open = s.store.list_found_links(&s.workspace).await.unwrap();
    assert_eq!(open.len(), 1);
}

#[tokio::test]
async fn the_inbox_does_not_add_a_link_that_is_there() {
    let s = set_up().await;
    let draft = s.link(LinkKind::Api, "Invoices REST");
    let link = s.store.create_link(draft.clone()).await.unwrap();
    s.drops_link("Invoices REST", "Paged, 50 per page.").await;
    // The user connects a task with their link.
    let task_ids = vec![s.task(&s.billing).await];
    let changed = s
        .store
        .update_link(&link.id, LinkDraft { task_ids, ..draft })
        .await;
    assert!(changed.is_ok(), "{changed:?}");
}

#[tokio::test]
async fn a_note_that_is_too_long_is_said_before_the_link_is_accepted() {
    let s = set_up().await;
    let note = "GET /invoices is paged, 50 per page.\n".repeat(120);
    let id = s.drops("Invoices REST", &note).await;
    s.store.accept_open_proposals(&id).await.unwrap();
    let look = s.store.review_drop(&id).await.unwrap().proposals.remove(0);
    let why = "A contract note can have at most 4000 characters.";
    assert_eq!(look.problem.as_deref(), Some(why));
    assert_eq!(look.proposal.state, ProposalState::Open);
    // Not even by hand, so that a task can be connected with the link later.
    let longer = look.proposal.draft.changed_to(look.proposal.draft.clone());
    assert_eq!(longer.unwrap_err(), why);
}

#[tokio::test]
async fn both_notes_of_a_double_are_kept() {
    let s = set_up().await;
    let draft = LinkDraft {
        note: "Dates are UTC.".into(),
        ..s.link(LinkKind::Api, "Invoices REST")
    };
    s.store.create_link(draft).await.unwrap();
    s.drops_link("invoices rest", "Paged, 50 per page.").await;
    s.drops_link("Invoices REST", "Dates are UTC.").await;
    let links = s.store.list_project_links(&s.workspace).await.unwrap();
    let notes: Vec<_> = links.iter().map(|l| l.note.as_str()).collect();
    assert_eq!(notes, ["Dates are UTC.\n\nPaged, 50 per page."]);
}

#[tokio::test]
async fn what_was_taken_back_is_said_again_when_the_same_words_come() {
    let s = set_up().await;
    let draft = s.link(LinkKind::Api, "Invoices");
    s.store.create_link(draft).await.unwrap();
    let from = s.task(&s.billing).await;
    let said = || s.store.told_by(&from);
    assert!(!s.store.withdraw_message(&from, &s.web).await.unwrap());
    for _ in 0..2 {
        let text = "amount became amountMinor.";
        s.store.leave_message(&from, &s.web, text).await.unwrap();
        assert_eq!(s.texts().await, [text]);
        assert_eq!(said().await.unwrap()[0].text.as_deref(), Some(text));
        assert!(s.store.withdraw_message(&from, &s.web).await.unwrap());
        assert!(s.texts().await.is_empty());
        assert_eq!(said().await.unwrap()[0].text, None);
    }
}
