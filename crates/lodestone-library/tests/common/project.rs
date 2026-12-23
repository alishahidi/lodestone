//! A project in a temporary folder beside a library.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_domain::{InstructionFile, ItemBody, LibraryItem, Project, ProjectSettings};
use lodestone_library::{Choice, FileLook, FileState, LibraryError, Look, ProjectLibrary, PullTo};
use lodestone_store::{ItemDraft, NewProject, Store, DB_FILE_NAME};

use super::item;

pub struct Setup {
    pub store: Store,
    pub project: Project,
    pub root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Setup {
    /// A project beside a library with these items.
    pub async fn new(items: Vec<LibraryItem>) -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let root = dir.path().join("billing-api");
        fs::create_dir(&root).expect("the test can be set up");
        let store = Store::open(&dir.path().join(DB_FILE_NAME))
            .await
            .expect("the test can be set up");
        let workspace = store
            .create_workspace("Acme", "")
            .await
            .expect("the test can be set up");
        let project = NewProject {
            workspace_id: workspace.id,
            name: "billing-api".into(),
            root_path: root.to_string_lossy().into_owned(),
            stack_hint: String::new(),
            settings: ProjectSettings::default(),
        };
        let project = store
            .create_project(&project)
            .await
            .expect("the test can be set up");
        let setup = Self {
            store,
            project,
            root,
            _dir: dir,
        };
        for item in items {
            setup.add(item).await;
        }
        setup
    }

    pub async fn add(&self, item: LibraryItem) -> LibraryItem {
        let draft = ItemDraft {
            name: item.name,
            used_by: None,
            body: item.body,
        };
        let workspace = &self.project.workspace_id;
        self.store
            .create_library_item(workspace, draft)
            .await
            .expect("the test can be set up")
    }

    /// Changes the text of an item in the library.
    pub async fn say(&self, name: &str, text: &str) {
        let item = self.item(name).await;
        let draft = ItemDraft {
            name: item.name,
            used_by: item.used_by,
            body: item.body.with_text(text),
        };
        let changed = self
            .store
            .update_library_item(&item.id, item.version, draft);
        changed.await.expect("the test can be set up");
    }

    pub async fn item(&self, name: &str) -> LibraryItem {
        let all = self.store.list_library(&self.project.workspace_id).await;
        let found = all
            .expect("the test can be set up")
            .into_iter()
            .find(|i| i.name == name);
        found.unwrap_or_else(|| panic!("no {name}"))
    }

    pub fn library(&self) -> ProjectLibrary<'_> {
        ProjectLibrary::new(&self.store, &self.project)
    }

    pub async fn look(&self) -> Look {
        self.library().look().await.expect("the test can be set up")
    }

    pub async fn file(&self, path: &str) -> FileLook {
        let look = self.look().await;
        let found = look.files.into_iter().find(|f| f.path == path);
        found.unwrap_or_else(|| panic!("no {path}"))
    }

    pub async fn apply(&self, choice: Choice) -> Vec<String> {
        let stamp = self.look().await.stamp;
        self.library()
            .apply(&stamp, &choice)
            .await
            .expect("the test can be set up")
            .files
    }

    pub async fn replace(&self, path: &str) -> Vec<String> {
        self.apply(Choice {
            only: Some(vec![path.into()]),
            replace: vec![path.into()],
        })
        .await
    }

    pub async fn pull(&self, path: &str, to: PullTo) -> Result<LibraryItem, LibraryError> {
        let stamp = self.look().await.stamp;
        self.library().pull(path, to, &stamp).await
    }

    pub async fn undo(&self) -> lodestone_library::Undone {
        let last = self
            .library()
            .last_apply()
            .await
            .expect("the test can be set up")
            .expect("the test can be set up");
        self.library()
            .undo(&last.id)
            .await
            .expect("the test can be set up")
    }

    pub fn write(&self, path: &str, text: &str) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("the test can be set up"))
            .expect("the test can be set up");
        fs::write(file, text).expect("the test can be set up");
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// Every file of the project but those of Lodestone's backups.
    pub fn files(&self) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).expect("the test can be set up") {
                let path = entry.expect("the test can be set up").path();
                let name = path
                    .strip_prefix(&self.root)
                    .expect("the test can be set up")
                    .to_owned();
                if [Path::new(".git"), Path::new(".lodestone")].contains(&name.as_path()) {
                    continue;
                }
                match path.is_dir() {
                    true => folders.push(path),
                    false => {
                        let text = fs::read_to_string(&path).expect("the test can be set up");
                        files.insert(name.to_string_lossy().into_owned(), text);
                    }
                }
            }
        }
        files
    }

    pub fn git(&self, args: &[&str]) {
        let done = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .status();
        assert!(
            done.expect("the test can be set up").success(),
            "git {args:?}"
        );
    }

    pub fn commit(&self) {
        if !self.root.join(".git").exists() {
            self.git(&["init", "--quiet"]);
        }
        self.git(&["add", "."]);
        let name = ["-c", "user.name=Acme", "-c", "user.email=dev@acme.example"];
        self.git(&[&name[..], &["commit", "--quiet", "-m", "All"]].concat());
    }
}

pub fn states(look: &Look) -> Vec<(&str, FileState)> {
    look.files
        .iter()
        .map(|f| (f.path.as_str(), f.state))
        .collect()
}

pub fn claude(text: &str) -> LibraryItem {
    let body = ItemBody::Instructions {
        file: InstructionFile::Claude,
        text: text.into(),
    };
    item("Acme Platform", body)
}

pub fn agents(text: &str) -> LibraryItem {
    let body = ItemBody::Instructions {
        file: InstructionFile::Agents,
        text: text.into(),
    };
    item("For every tool", body)
}

pub fn rule(name: &str, text: &str) -> LibraryItem {
    let body = ItemBody::Rule {
        paths: vec![],
        priority: 50,
        text: text.into(),
    };
    item(name, body)
}
