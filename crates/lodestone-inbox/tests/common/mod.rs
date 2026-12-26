//! A workspace with two projects and a small library.

use lodestone_domain::{
    InboxDrop, InboxKind, ItemBody, Material, MaterialContent, ProjectSettings, Workspace,
};
use lodestone_store::{ItemDraft, NewDrop, NewProject, Store, DB_FILE_NAME};

pub struct Setup {
    pub store: Store,
    pub workspace: Workspace,
    pub dir: tempfile::TempDir,
}

pub fn rule(name: &str, text: &str) -> ItemDraft {
    ItemDraft {
        name: name.into(),
        used_by: None,
        body: ItemBody::Rule {
            paths: vec![],
            priority: 50,
            text: text.into(),
        },
    }
}

pub fn text(name: &str, text: &str) -> Material {
    Material {
        name: name.into(),
        content: MaterialContent::Text(text.into()),
    }
}

pub fn picture(name: &str, bytes: &[u8]) -> Material {
    Material {
        name: name.into(),
        content: MaterialContent::File {
            media_type: "image/png".into(),
            bytes: bytes.to_vec(),
        },
    }
}

impl Setup {
    pub async fn new() -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let store = Store::open(&dir.path().join(DB_FILE_NAME)).await;
        let store = store.expect("the test can be set up");
        let workspace = store.create_workspace("Acme", "").await;
        let setup = Self {
            store,
            workspace: workspace.expect("the test can be set up"),
            dir,
        };
        setup.project("billing", "Java, Spring").await;
        setup.project("mobile", "").await;
        setup
            .item(rule(
                "Java style",
                "Use records for DTOs.\nUse BigDecimal for money.",
            ))
            .await;
        setup
    }

    pub async fn project(&self, name: &str, hint: &str) -> String {
        let root = self.dir.path().join("projects").join(name);
        let new = NewProject {
            workspace_id: self.workspace.id.clone(),
            name: name.into(),
            root_path: root.display().to_string(),
            stack_hint: hint.into(),
            settings: ProjectSettings::default(),
        };
        let project = self.store.create_project(&new).await;
        project.expect("the test can be set up").id
    }

    pub async fn item(&self, draft: ItemDraft) -> String {
        let item = self
            .store
            .create_library_item(&self.workspace.id, draft)
            .await;
        item.expect("the test can be set up").id
    }

    pub async fn dropped(&self, material: Vec<Material>) -> InboxDrop {
        self.dropped_as(InboxKind::Dropped, material).await
    }

    pub async fn dropped_as(&self, kind: InboxKind, material: Vec<Material>) -> InboxDrop {
        let new = NewDrop {
            kind,
            name: "Friday".into(),
            material,
            notes: vec!["Seen before.".into()],
        };
        let dropped = self.store.add_drop(&self.workspace.id, &new).await;
        dropped.expect("the test can be set up")
    }
}
