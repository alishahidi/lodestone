//! The library in real folders: what is written, what stays, and the way back.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{item, library};
use lodestone_domain::{
    InstructionFile, ItemBody, ItemFile, LibraryItem, Project, ProjectSettings,
};
use lodestone_library::{
    Choice, FileLook, FileState, Instruction, InstructionFrom, LibraryError, Look, ProjectLibrary,
    PullTo,
};
use lodestone_store::{ItemDraft, NewProject, Store, DB_FILE_NAME};

struct Setup {
    store: Store,
    project: Project,
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Setup {
    /// A project beside a library with these items.
    async fn new(items: Vec<LibraryItem>) -> Self {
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

    async fn add(&self, item: LibraryItem) -> LibraryItem {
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
    async fn say(&self, name: &str, text: &str) {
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

    async fn item(&self, name: &str) -> LibraryItem {
        let all = self.store.list_library(&self.project.workspace_id).await;
        let found = all
            .expect("the test can be set up")
            .into_iter()
            .find(|i| i.name == name);
        found.unwrap_or_else(|| panic!("no {name}"))
    }

    fn library(&self) -> ProjectLibrary<'_> {
        ProjectLibrary::new(&self.store, &self.project)
    }

    async fn look(&self) -> Look {
        self.library().look().await.expect("the test can be set up")
    }

    async fn file(&self, path: &str) -> FileLook {
        let look = self.look().await;
        let found = look.files.into_iter().find(|f| f.path == path);
        found.unwrap_or_else(|| panic!("no {path}"))
    }

    async fn apply(&self, choice: Choice) -> Vec<String> {
        let stamp = self.look().await.stamp;
        self.library()
            .apply(&stamp, &choice)
            .await
            .expect("the test can be set up")
            .files
    }

    async fn replace(&self, path: &str) -> Vec<String> {
        self.apply(Choice {
            only: Some(vec![path.into()]),
            replace: vec![path.into()],
        })
        .await
    }

    async fn pull(&self, path: &str, to: PullTo) -> Result<LibraryItem, LibraryError> {
        let stamp = self.look().await.stamp;
        self.library().pull(path, to, &stamp).await
    }

    async fn undo(&self) -> lodestone_library::Undone {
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

    fn write(&self, path: &str, text: &str) {
        let file = self.root.join(path);
        fs::create_dir_all(file.parent().expect("the test can be set up"))
            .expect("the test can be set up");
        fs::write(file, text).expect("the test can be set up");
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// Every file of the project but those of Lodestone's backups.
    fn files(&self) -> BTreeMap<String, String> {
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

    fn git(&self, args: &[&str]) {
        let done = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .status();
        assert!(
            done.expect("the test can be set up").success(),
            "git {args:?}"
        );
    }

    fn commit(&self) {
        if !self.root.join(".git").exists() {
            self.git(&["init", "--quiet"]);
        }
        self.git(&["add", "."]);
        let name = ["-c", "user.name=Acme", "-c", "user.email=dev@acme.example"];
        self.git(&[&name[..], &["commit", "--quiet", "-m", "All"]].concat());
    }
}

fn states(look: &Look) -> Vec<(&str, FileState)> {
    look.files
        .iter()
        .map(|f| (f.path.as_str(), f.state))
        .collect()
}

fn claude(text: &str) -> LibraryItem {
    let body = ItemBody::Instructions {
        file: InstructionFile::Claude,
        text: text.into(),
    };
    item("Acme Platform", body)
}

fn agents(text: &str) -> LibraryItem {
    let body = ItemBody::Instructions {
        file: InstructionFile::Agents,
        text: text.into(),
    };
    item("For every tool", body)
}

fn rule(name: &str, text: &str) -> LibraryItem {
    let body = ItemBody::Rule {
        paths: vec![],
        priority: 50,
        text: text.into(),
    };
    item(name, body)
}

const RULE: &str = ".claude/rules/tests.md";

#[tokio::test]
async fn a_whole_library_comes_in_and_goes_out_again() {
    let setup = Setup::new(library()).await;
    let mcp = "{\n\t\"mcpServers\": {\n\t\t\"mine\": { \"command\": \"x\" }\n\t}\n}\n";
    setup.write(
        "CLAUDE.md",
        "# billing-api\n\nThe database runs on port 5433.\n",
    );
    setup.write(".mcp.json", mcp);
    let before = setup.files();

    assert!(!setup.library().is_applied().await.unwrap());
    let look = setup.look().await;
    assert_eq!(look.notes, Vec::<String>::new());
    assert_eq!(look.files.len(), 14);
    // Looking writes nothing.
    assert_eq!(setup.files(), before);
    let applied = setup.library().apply(&look.stamp, &Choice::default()).await;
    let applied = applied.unwrap();
    assert_eq!(applied.files.len(), 14);
    let claude = setup.read("CLAUDE.md");
    assert!(claude.starts_with(&before["CLAUDE.md"]), "{claude}");
    assert!(claude.contains("Invoices, payments"), "{claude}");
    assert!(setup
        .read(".mcp.json")
        .contains("\t\t\"mine\": { \"command\": \"x\" }"));
    // The files are exactly what was shown.
    for file in &look.files {
        assert_eq!(file.after.as_deref(), Some(setup.read(&file.path).as_str()));
    }

    // The copies are there, and git does not see them.
    let backup = setup.root.join(applied.backup.unwrap());
    assert_eq!(fs::read_to_string(backup.join(".mcp.json")).unwrap(), mcp);
    assert!(!backup.join("AGENTS.md").exists());
    assert_eq!(setup.read(".lodestone/backups/.gitignore"), "*\n");

    let look = setup.look().await;
    assert!(
        look.files.iter().all(|f| f.state == FileState::Same),
        "{look:?}"
    );
    assert!(setup.library().is_applied().await.unwrap());
    assert!(setup.apply(Choice::default()).await.is_empty());

    let undone = setup.undo().await;
    assert_eq!((undone.back.len(), undone.left.len()), (14, 0));
    assert_eq!(setup.files(), before);
    // Also the folders that were made for it.
    assert!(!setup.root.join(".claude").exists());
    assert!(!setup.library().is_applied().await.unwrap());
    assert!(setup.library().last_apply().await.unwrap().is_none());
}

#[tokio::test]
async fn an_empty_library_takes_its_files_away() {
    let setup = Setup::new(library()).await;
    setup.write("CLAUDE.md", "# Mine\n");
    let before = setup.files();
    setup.apply(Choice::default()).await;
    for item in setup
        .store
        .list_library(&setup.project.workspace_id)
        .await
        .unwrap()
    {
        setup.store.delete_library_item(&item.id).await.unwrap();
    }
    let look = setup.look().await;
    assert!(
        look.files.iter().all(|f| f.state == FileState::Removed),
        "{look:?}"
    );
    setup.apply(Choice::default()).await;
    assert_eq!(setup.files(), before);
    assert!(setup.look().await.files.is_empty());
    // And that can be undone too.
    setup.undo().await;
    assert_eq!(setup.files().len(), 14);
}

#[tokio::test]
async fn a_file_of_the_user_is_only_replaced_when_they_say_so() {
    let setup = Setup::new(vec![rule("Tests", "Test behaviour.")]).await;
    setup.write(RULE, "My own rule.\n");
    assert_eq!(setup.file(RULE).await.state, FileState::Yours);
    setup.apply(Choice::default()).await;
    assert_eq!(setup.read(RULE), "My own rule.\n");
    assert_eq!(setup.replace(RULE).await, [RULE]);
    assert_eq!(setup.read(RULE), "Test behaviour.\n");
    setup.undo().await;
    assert_eq!(setup.read(RULE), "My own rule.\n");
    assert_eq!(setup.file(RULE).await.state, FileState::Yours);
}

#[tokio::test]
async fn what_somebody_changed_by_hand_is_kept_pulled_or_put_back() {
    let setup = Setup::new(vec![rule("Tests", "Test behaviour.")]).await;
    setup.apply(Choice::default()).await;
    let by_hand = "Test behaviour.\nAnd errors.\n";

    // Kept, also when the library goes on.
    setup.write(RULE, by_hand);
    setup.say("Tests", "Test it.").await;
    assert_eq!(setup.file(RULE).await.state, FileState::ByHand);
    setup.apply(Choice::default()).await;
    assert_eq!(setup.read(RULE), by_hand);

    // Only for this project.
    let own = setup.pull(RULE, PullTo::ThisProject).await.unwrap();
    assert_eq!(own.project_id.as_deref(), Some(setup.project.id.as_str()));
    assert_eq!(own.body.text(), Some(by_hand.trim_end()));
    assert_eq!(setup.file(RULE).await.state, FileState::Same);
    setup.store.delete_library_item(&own.id).await.unwrap();

    // For everybody.
    assert_eq!(setup.file(RULE).await.state, FileState::Updated);
    setup.apply(Choice::default()).await;
    setup.write(RULE, by_hand);
    let pulled = setup.pull(RULE, PullTo::Library).await.unwrap();
    assert_eq!(pulled.project_id, None);
    let item = setup.item("Tests").await;
    assert_eq!(item.body.text(), Some(by_hand.trim_end()));
    // From here on the library may change it again.
    setup.say("Tests", "Test it.").await;
    assert_eq!(setup.file(RULE).await.state, FileState::Updated);
    setup.apply(Choice::default()).await;

    // Put back, also when it is gone.
    fs::remove_file(setup.root.join(RULE)).unwrap();
    let gone = setup.file(RULE).await;
    assert_eq!((gone.state, gone.after), (FileState::ByHand, None));
    setup.replace(RULE).await;
    assert_eq!(setup.read(RULE), "Test it.\n");
}

#[tokio::test]
async fn a_secret_is_not_pulled_into_the_library() {
    let setup = Setup::new(vec![rule("Tests", "Test behaviour.")]).await;
    setup.apply(Choice::default()).await;
    let key = format!("ghp_{}", "a1B2c3D4e5F6".repeat(3));
    setup.write(RULE, &format!("Use the token {key}.\n"));
    let pulled = setup.pull(RULE, PullTo::Library).await;
    let why = pulled.unwrap_err().to_string();
    assert!(why.contains("secret") && !why.contains(&key), "{why}");
}

#[tokio::test]
async fn nothing_is_written_that_the_user_has_not_seen() {
    let setup = Setup::new(vec![claude("Be kind.")]).await;
    setup.write("CLAUDE.md", "# Mine\n");
    let stamp = setup.look().await.stamp;
    setup.write("CLAUDE.md", "# Mine, and more\n");
    let late = setup.library().apply(&stamp, &Choice::default()).await;
    assert!(matches!(late, Err(LibraryError::Changed)));
    let stamp = setup.look().await.stamp;
    setup.say("Acme Platform", "Be quick.").await;
    let late = setup.library().apply(&stamp, &Choice::default()).await;
    assert!(matches!(late, Err(LibraryError::Changed)));
    assert_eq!(setup.read("CLAUDE.md"), "# Mine, and more\n");
}

#[tokio::test]
async fn undoing_leaves_what_changed_since() {
    let setup = Setup::new(vec![claude("Be kind."), rule("Tests", "Test.")]).await;
    setup.apply(Choice::default()).await;
    let first = setup.library().last_apply().await.unwrap().unwrap();
    let changed = format!("{}Mine.\n", setup.read("CLAUDE.md"));
    setup.write("CLAUDE.md", &changed);
    let undone = setup.undo().await;
    assert_eq!(undone.left, ["CLAUDE.md"]);
    assert_eq!(
        setup.files(),
        BTreeMap::from([("CLAUDE.md".into(), changed)])
    );
    let again = setup.library().undo(&first.id).await;
    assert!(matches!(again, Err(LibraryError::NothingToUndo)));
}

#[tokio::test]
async fn without_the_copies_nothing_is_undone() {
    let setup = Setup::new(vec![claude("Be kind."), rule("Tests", "Test.")]).await;
    setup.write("CLAUDE.md", "# Mine\n");
    setup.apply(Choice::default()).await;
    let after = setup.files();
    fs::remove_dir_all(setup.root.join(".lodestone")).unwrap();
    let last = setup.library().last_apply().await.unwrap().unwrap();
    let undone = setup.library().undo(&last.id).await;
    assert!(matches!(undone, Err(LibraryError::NoBackup(path)) if path == "CLAUDE.md"));
    assert_eq!(setup.files(), after);
}

#[tokio::test]
async fn agents_md_is_never_hidden_by_a_new_claude_md() {
    let setup = Setup::new(vec![claude("Be kind.")]).await;
    setup.write("AGENTS.md", "# How to work here\n");
    setup.apply(Choice::default()).await;
    let text = setup.read("CLAUDE.md");
    assert!(text.contains("\n@AGENTS.md\n\nBe kind.\n"), "{text}");
    assert_eq!(setup.read("AGENTS.md"), "# How to work here\n");
    // It stays so the next time, and the line is not taken for a change by hand.
    assert_eq!(setup.file("CLAUDE.md").await.state, FileState::Same);
    setup.write("CLAUDE.md", &text.replace("Be kind.", "Be quick."));
    let pulled = setup.pull("CLAUDE.md", PullTo::Library).await.unwrap();
    assert_eq!(pulled.body.text(), Some("Be quick."));

    // A project with its own CLAUDE.md decided about that already.
    let setup = Setup::new(vec![claude("Be kind.")]).await;
    setup.write("AGENTS.md", "# How to work here\n");
    setup.write("CLAUDE.md", "# Mine\n");
    setup.apply(Choice::default()).await;
    assert!(!setup.read("CLAUDE.md").contains("@AGENTS.md"));
}

#[tokio::test]
async fn the_user_is_told_when_agents_md_is_not_read() {
    let setup = Setup::new(vec![agents("Run the tests.")]).await;
    assert!(setup.look().await.notes.is_empty());
    setup.write("CLAUDE.md", "# Mine\n");
    let notes = setup.look().await.notes;
    assert!(notes[0].contains("does not read AGENTS.md"), "{notes:?}");
    setup.write("CLAUDE.md", "See @AGENTS.md.\n");
    assert!(setup.look().await.notes.is_empty());
}

#[tokio::test]
async fn a_broken_settings_file_is_left_alone_and_the_rest_goes_on() {
    let setup = Setup::new(library()).await;
    let broken = "{\n  // mine\n}\n";
    setup.write(".claude/settings.json", broken);
    let look = setup.look().await;
    let file = look
        .files
        .iter()
        .find(|f| f.path == ".claude/settings.json");
    assert_eq!(file.unwrap().state, FileState::Refused);
    assert!(file.unwrap().why.as_ref().unwrap().contains("not JSON"));
    let written = setup.apply(Choice::default()).await;
    assert_eq!(written.len(), 13);
    assert_eq!(setup.read(".claude/settings.json"), broken);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_is_not_followed() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let setup = Setup::new(library()).await;
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("AGENTS.md"), "Not this project.\n").unwrap();
    symlink(outside.path(), setup.root.join(".claude")).unwrap();
    symlink(
        outside.path().join("AGENTS.md"),
        setup.root.join("AGENTS.md"),
    )
    .unwrap();
    setup.write(".mcp.json", "{}");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let mcp = setup.root.join(".mcp.json");
    fs::set_permissions(&mcp, fs::Permissions::from_mode(0o600)).unwrap();

    let written = setup.apply(Choice::default()).await;
    assert_eq!(written, [".mcp.json", "CLAUDE.md", "docs/project-map.md"]);
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    // The keys in it are still for the user alone, also in the copy and afterwards.
    assert_eq!(mode(&mcp), 0o600);
    let last = setup.library().last_apply().await.unwrap().unwrap();
    let copy = setup.root.join(".lodestone/backups").join(&last.id);
    assert_eq!(mode(&copy.join(".mcp.json")), 0o600);
    setup.undo().await;
    assert_eq!(
        (mode(&mcp), setup.read(".mcp.json").as_str()),
        (0o600, "{}")
    );
}

#[cfg(unix)]
#[tokio::test]
async fn when_one_file_fails_none_is_changed() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new(library()).await;
    setup.write("CLAUDE.md", "# Mine\n");
    setup.write("docs/a.md", "a\n");
    let before = setup.files();
    let stamp = setup.look().await.stamp;
    let docs = setup.root.join("docs");
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(docs.join("probe"), "").is_ok() {
        return; // The administrator may write everywhere.
    }
    let failed = setup.library().apply(&stamp, &Choice::default()).await;
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(failed, Err(LibraryError::File(_))), "{failed:?}");
    assert_eq!(setup.files(), before);
    assert!(setup.library().last_apply().await.unwrap().is_none());
    assert!(!setup.library().is_applied().await.unwrap());
}

#[tokio::test]
async fn files_that_no_task_sees_are_named() {
    let setup = Setup::new(vec![claude("Be kind."), rule("Tests", "Test.")]).await;
    let look = setup.look().await;
    assert!(setup
        .library()
        .uncommitted(&look.files)
        .await
        .unwrap()
        .is_none());
    setup.write(".gitignore", ".claude/\n");
    setup.commit();
    setup.apply(Choice::default()).await;
    let look = setup.look().await;
    let found = setup
        .library()
        .uncommitted(&look.files)
        .await
        .unwrap()
        .unwrap();
    let rules = [".claude/rules/lodestone-order.md", RULE];
    assert_eq!(found.files, [&rules[..], &["CLAUDE.md"]].concat());
    assert_eq!(found.ignored, rules);
    setup.git(&["add", "--force", ".claude"]);
    setup.commit();
    let found = setup
        .library()
        .uncommitted(&look.files)
        .await
        .unwrap()
        .unwrap();
    assert!(found.files.is_empty(), "{found:?}");
    // What was taken away is a change too.
    setup.undo().await;
    let look = setup.look().await;
    let found = setup
        .library()
        .uncommitted(&look.files)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.files.len(), 3);
}

#[tokio::test]
async fn what_another_computer_wrote_counts_as_lodestones() {
    let setup = Setup::new(vec![rule("Tests", "Test.")]).await;
    setup.apply(Choice::default()).await;
    let known = BTreeMap::new();
    let id = &setup.project.id;
    setup.store.set_library_files(id, &known).await.unwrap();
    assert!(states(&setup.look().await)
        .iter()
        .all(|(_, s)| *s == FileState::Same));
    setup.say("Tests", "Test more.").await;
    assert_eq!(setup.file(RULE).await.state, FileState::Updated);
}

#[tokio::test]
async fn a_folder_that_is_gone_is_said() {
    let setup = Setup::new(library()).await;
    fs::remove_dir(&setup.root).unwrap();
    let look = setup.library().look().await;
    assert!(matches!(look, Err(LibraryError::NoFolder(_))));
}

fn told(all: &[Instruction]) -> Vec<(InstructionFrom, &str)> {
    all.iter().map(|i| (i.from, i.name.as_str())).collect()
}

#[tokio::test]
async fn what_a_session_is_told_about_a_file() {
    use InstructionFrom::*;
    let mut items = library();
    let tests = ItemBody::Rule {
        paths: vec!["*test*".into()],
        priority: 90,
        text: "Test behaviour.".into(),
    };
    items.push(item("Tests", tests));
    items.push(rule("Commits", "Short."));
    let setup = Setup::new(items).await;
    setup.write("CLAUDE.md", "# Mine\n");
    setup.write("src/db/CLAUDE.md", "Postgres 16.\n");
    setup.write(
        ".claude/rules/own/sql.md",
        "---\npaths: \"*.sql\"\n---\nCapital letters.\n",
    );
    setup.write(".claude/rules/broken.md", "---\npaths: [\n---\nNever.\n");
    let library = setup.library();
    let all = library
        .instructions_for("src/db/invoices.sql")
        .await
        .unwrap();
    let expected = [
        (WholeRule, "Money and rounding"),
        (WholeRule, "Commits"),
        (Instructions, "Acme Platform"),
        (Project, "CLAUDE.md"),
        (Instructions, "For every tool"),
        (Project, "src/db/CLAUDE.md"),
        (ScopedRule, "Persistence"),
        (Project, ".claude/rules/own/sql.md"),
        (Lodestone, ".claude/rules/lodestone-lookup.md"),
        (Lodestone, ".claude/rules/lodestone-order.md"),
    ];
    assert_eq!(told(&all), expected);
    assert_eq!(all[0].priority, Some(80));
    assert_eq!(all[3].text, "# Mine");
    assert_eq!(all[7].text, "Capital letters.");

    // The same after it is applied, and with another file and another order.
    setup.apply(Choice::default()).await;
    let again = library.instructions_for("./src/db/invoices.sql").await;
    assert_eq!(told(&again.unwrap()), expected);
    let mut order = lodestone_domain::library::default_order();
    order.swap(1, 2);
    let workspace = &setup.project.workspace_id;
    setup
        .store
        .set_instruction_order(workspace, &order)
        .await
        .unwrap();
    let other = library
        .instructions_for("tests/invoice_test.py")
        .await
        .unwrap();
    assert_eq!(
        told(&other)[..2],
        [(ScopedRule, "Tests"), (WholeRule, "Money and rounding")]
    );
    assert!(!told(&other).contains(&(ScopedRule, "Persistence")));

    // What somebody changed by hand is what a session gets.
    let money = ".claude/rules/money-and-rounding.md";
    setup.write(money, "Round down.\n");
    let all = library.instructions_for("a.py").await.unwrap();
    assert_eq!(
        (all[0].text.as_str(), all[0].by_hand),
        ("Round down.", true)
    );
    fs::remove_file(setup.root.join(money)).unwrap();
    let all = library.instructions_for("a.py").await.unwrap();
    assert_ne!(all[0].name, "Money and rounding");

    let outside = library.instructions_for("../other/a.py").await;
    assert!(matches!(outside, Err(LibraryError::Outside(_))));
}

#[tokio::test]
async fn agents_md_that_nobody_reads_is_not_told() {
    let setup = Setup::new(vec![agents("Run the tests.")]).await;
    let library = setup.library();
    assert_eq!(library.instructions_for("a.py").await.unwrap().len(), 2);
    setup.write("CLAUDE.md", "# Mine\n");
    let all = library.instructions_for("a.py").await.unwrap();
    assert!(!told(&all).iter().any(|(_, name)| *name == "For every tool"));
}

#[tokio::test]
async fn lines_changed_by_hand_are_counted() {
    let setup = Setup::new(vec![rule("Tests", "One.\nTwo.")]).await;
    setup.apply(Choice::default()).await;
    setup.write(RULE, "One.\nThree.\nFour.\n");
    assert_eq!(setup.file(RULE).await.lines_by_hand(), (2, 1));
}

#[cfg(unix)]
#[tokio::test]
async fn the_files_of_a_skill_come_in_are_pulled_and_go() {
    use std::os::unix::fs::PermissionsExt;
    let script = ItemFile {
        path: "scripts/check.py".into(),
        text: "print('one')\n".into(),
        executable: true,
    };
    let body = ItemBody::Skill {
        description: "For checks".into(),
        tags: vec![],
        text: "Run scripts/check.py.".into(),
        files: vec![script],
    };
    let setup = Setup::new(vec![item("checks", body)]).await;
    setup.apply(Choice::default()).await;
    let path = ".claude/skills/checks/scripts/check.py";
    let mode = fs::metadata(setup.root.join(path))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o100, 0o100);

    fs::write(setup.root.join(path), "print('two')\n\n").unwrap();
    let pulled = setup.pull(path, PullTo::Library).await.unwrap();
    assert_eq!(pulled.body.text(), Some("Run scripts/check.py."));
    assert_eq!(pulled.body.files()[0].text, "print('two')\n\n");
    assert!(pulled.body.files()[0].executable);
    assert_eq!(setup.file(path).await.state, FileState::Same);

    // With a tag it is for certain tasks, and no file of the project any more.
    let ItemBody::Skill {
        description,
        text,
        files,
        ..
    } = pulled.body
    else {
        panic!("not a skill");
    };
    let tags = vec!["db".into()];
    let draft = ItemDraft {
        name: pulled.name,
        used_by: None,
        body: ItemBody::Skill {
            description,
            tags,
            text,
            files,
        },
    };
    let changed = setup
        .store
        .update_library_item(&pulled.id, pulled.version, draft);
    changed.await.unwrap();
    setup.apply(Choice::default()).await;
    assert!(!setup.root.join(".claude").exists());
}
