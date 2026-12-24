//! Lodestone's use of git, on real repositories in temporary folders.

use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_git::{ChangeKind, Git, GitError, Merged, PlanBranch, Vcs, Worktree};

/// A repository with one commit, and a place for worktrees next to it.
struct Repo {
    dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let root = dir.path().join("billing-api");
        std::fs::create_dir(&root).expect("the test can be set up");
        let repo = Self { dir, root };
        repo.git(&["init", "--quiet", "--initial-branch=main"]);
        repo.git(&["config", "user.name", "Acme Developer"]);
        repo.git(&["config", "user.email", "dev@acme.example"]);
        repo.write("invoice.py", "def total(xs):\n    return sum(xs)\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "First"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        run(&self.root, args)
    }

    fn write(&self, file: &str, text: &str) {
        write(&self.root, file, text);
    }

    fn place(&self, name: &str) -> PathBuf {
        self.dir.path().join("worktrees").join(name)
    }

    async fn worktree(&self, name: &str) -> Worktree {
        let tip = Git.open_branch(&self.root, &branch()).await;
        let tip = tip.expect("the branch can be made");
        let tree = Git.add_worktree(&self.root, &self.place(name), &tip).await;
        tree.expect("the worktree can be made")
    }

    /// Everything of the person's that must stay as it is.
    fn own(&self) -> [String; 4] {
        [
            self.git(&["rev-parse", "main"]),
            self.git(&["symbolic-ref", "HEAD"]),
            self.git(&["status", "--porcelain"]),
            self.git(&["diff"]),
        ]
    }
}

fn run(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn write(folder: &Path, file: &str, text: &str) {
    let path = folder.join(file);
    std::fs::create_dir_all(path.parent().expect("a file has a folder")).expect("it can be made");
    std::fs::write(path, text).expect("it can be written");
}

fn branch() -> PlanBranch {
    PlanBranch::new("lodestone/many-currencies").expect("a branch of Lodestone")
}

#[tokio::test]
async fn no_task_writes_to_a_shared_branch() {
    for bad in [
        "lodestone/",
        "lodestone/../main",
        "lodestone/a b",
        "lodestone/-x",
        "--force",
        "",
    ] {
        assert_eq!(PlanBranch::new(bad), None, "{bad}");
    }
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "rate.txt", "2\n");
    Git.collect(&tree).await.unwrap();
    Git.commit(&tree, "Rate").await.unwrap();
    // Also when the user has something else checked out.
    repo.git(&["switch", "--quiet", "-c", "mine"]);
    let before = repo.own();
    let main = PlanBranch::new("main").unwrap();
    for refused in [
        Git.open_branch(&repo.root, &main).await.unwrap_err(),
        Git.merge(&repo.root, &tree, &main).await.unwrap_err(),
    ] {
        assert!(matches!(refused, GitError::Refused(_)), "{refused}");
    }
    assert_eq!(repo.own(), before);
}

#[tokio::test]
async fn ignored_paths_are_told_apart() {
    let repo = Repo::new();
    repo.write(".gitignore", ".claude/\n*.py\n");
    let paths = [".claude/rules/a.md", "CLAUDE.md", "invoice.py", "b c.py"].map(String::from);
    let found = Git.ignored_of(&repo.root, &paths).await.unwrap();
    // `invoice.py` is in a commit already.
    assert_eq!(found, [".claude/rules/a.md", "b c.py"]);
    let none = Git.ignored_of(&repo.root, &paths[1..2]).await.unwrap();
    assert!(none.is_empty());
}

#[tokio::test]
async fn a_task_becomes_one_commit_and_the_persons_work_stays() {
    let repo = Repo::new();
    // Work in progress, staged and not, and a file git does not know.
    repo.write("invoice.py", "staged\n");
    repo.git(&["add", "."]);
    repo.write("invoice.py", "not staged\n");
    repo.write("notes.txt", "mine\n");
    let before = repo.own();

    let tree = repo.worktree("BIL-1").await;
    // The task starts from the last commit, without the work in progress.
    let text = std::fs::read_to_string(tree.path.join("invoice.py")).unwrap();
    assert!(text.contains("sum(xs)"));
    write(
        &tree.path,
        "invoice.py",
        "def total(xs, rate):\n    return sum(xs) * rate\n",
    );
    write(&tree.path, "tests/test invoice é.py", "new\n");
    let changes = Git.collect(&tree).await.unwrap();
    let found: Vec<_> = changes.iter().map(|c| (c.path.as_str(), c.kind)).collect();
    assert_eq!(
        found,
        [
            ("invoice.py", ChangeKind::Modified),
            ("tests/test invoice é.py", ChangeKind::Added)
        ]
    );
    assert!(Git
        .diff(&tree)
        .await
        .unwrap()
        .contains("+    return sum(xs) * rate"));

    // Made by a test run, after the changes were collected.
    write(&tree.path, "report.xml", "junk");
    let commit = Git
        .commit(&tree, "[lodestone] # Add a rate\n\nBIL-1")
        .await
        .unwrap();
    let merged = Git.merge(&repo.root, &tree, &branch()).await.unwrap();
    assert_eq!(merged, Merged::Done(commit.clone()));
    Git.remove_worktree(&repo.root, &tree.path).await.unwrap();

    assert_eq!(repo.own(), before);
    assert_eq!(repo.git(&["rev-parse", branch().name()]), commit);
    let log = repo.git(&["log", "--format=%s|%an", "main..lodestone/many-currencies"]);
    assert_eq!(log, "[lodestone] # Add a rate|Acme Developer");
    let files = repo.git(&["ls-tree", "-r", "--name-only", "-z", &commit]);
    assert!(!files.contains("report.xml"), "{files}");
    assert!(!tree.path.exists());
    assert_eq!(repo.git(&["for-each-ref", "refs/lodestone"]), "");
}

#[tokio::test]
async fn what_claude_code_committed_itself_is_in_the_one_commit() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "a.py", "a\n");
    run(&tree.path, &["add", "."]);
    run(&tree.path, &["commit", "--quiet", "-m", "wip"]);
    write(&tree.path, "b.py", "b\n");
    std::fs::remove_file(tree.path.join("invoice.py")).unwrap();
    let changes = Git.collect(&tree).await.unwrap();
    assert_eq!(changes.len(), 3, "{changes:?}");
    assert!(changes
        .iter()
        .any(|c| c.path == "invoice.py" && c.kind == ChangeKind::Deleted));
    Git.commit(&tree, "[lodestone] Both").await.unwrap();
    assert_eq!(
        run(&tree.path, &["log", "--format=%s", "main..HEAD"]),
        "[lodestone] Both"
    );
}

#[tokio::test]
async fn a_repository_inside_is_noticed_and_ignored_files_are_not_listed() {
    let repo = Repo::new();
    repo.write(".gitignore", "target/\n");
    repo.git(&["add", ".gitignore"]);
    repo.git(&["commit", "--quiet", "-m", "Ignore"]);
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "target/out", "x");
    // Not ignored by the project, but never meant for it.
    write(&tree.path, "web/node_modules/left-pad/index.js", "x");
    write(&tree.path, "__pycache__/a.pyc", "x");
    write(&tree.path, "vendor/lib/a", "x");
    let inner = tree.path.join("vendor/lib");
    run(&inner, &["init", "--quiet"]);
    run(&inner, &["add", "."]);
    let who = ["-c", "user.name=a", "-c", "user.email=a@acme.example"];
    run(
        &inner,
        &[&who[..], &["commit", "--quiet", "-m", "x"]].concat(),
    );
    let changes = Git.collect(&tree).await.unwrap();
    let found: Vec<_> = changes
        .iter()
        .map(|c| (c.path.as_str(), c.is_repository))
        .collect();
    assert_eq!(found, [("vendor/lib", true)]);
}

#[tokio::test]
async fn a_branch_that_moved_on_is_built_upon_and_must_be_checked_again() {
    let repo = Repo::new();
    let first = repo.worktree("BIL-1").await;
    let second = repo.worktree("BIL-2").await;
    write(&first.path, "a.py", "a\n");
    write(&second.path, "b.py", "b\n");
    for (tree, title) in [(&first, "[lodestone] A"), (&second, "[lodestone] B")] {
        Git.collect(tree).await.unwrap();
        Git.commit(tree, title).await.unwrap();
    }
    let done = Git.merge(&repo.root, &first, &branch()).await.unwrap();
    let Merged::Done(tip) = done else {
        panic!("{done:?}")
    };
    // Left by a check: it must not be in the way.
    write(&second.path, "a.py", "junk\n");
    let moved = Git.merge(&repo.root, &second, &branch()).await.unwrap();
    let Merged::Moved(tree) = moved else {
        panic!("{moved:?}")
    };
    assert_eq!(tree.base, tip);
    assert_eq!(
        repo.git(&["rev-parse", branch().name()]),
        tip,
        "not merged yet"
    );
    assert_eq!(
        std::fs::read_to_string(tree.path.join("a.py")).unwrap(),
        "a\n"
    );
    let changes = Git.collect(&tree).await.unwrap();
    assert_eq!(changes.len(), 1, "only its own: {changes:?}");
    let merged = Git.merge(&repo.root, &tree, &branch()).await.unwrap();
    assert!(matches!(merged, Merged::Done(_)));
    let log = repo.git(&["log", "--format=%s", "main..lodestone/many-currencies"]);
    assert_eq!(log, "[lodestone] B\n[lodestone] A");
}

#[tokio::test]
async fn a_conflict_changes_nothing() {
    let repo = Repo::new();
    let first = repo.worktree("BIL-1").await;
    let second = repo.worktree("BIL-2").await;
    for (tree, text) in [(&first, "one\n"), (&second, "two\n")] {
        write(&tree.path, "invoice.py", text);
        Git.collect(tree).await.unwrap();
        Git.commit(tree, "[lodestone] Change").await.unwrap();
    }
    Git.merge(&repo.root, &first, &branch()).await.unwrap();
    let tip = repo.git(&["rev-parse", branch().name()]);
    let mine = run(&second.path, &["rev-parse", "HEAD"]);
    let conflict = Git.merge(&repo.root, &second, &branch()).await.unwrap();
    assert_eq!(conflict, Merged::Conflict(vec!["invoice.py".into()]));
    assert_eq!(repo.git(&["rev-parse", branch().name()]), tip);
    assert_eq!(run(&second.path, &["rev-parse", "HEAD"]), mine);
    assert_eq!(run(&second.path, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn what_is_left_in_a_worktree_is_kept() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "invoice.py", "fixed by hand\n");
    // Starting the task again needs the same folder.
    let again = repo.worktree("BIL-1").await;
    assert_eq!(run(&again.path, &["status", "--porcelain"]), "");
    let kept = repo.git(&[
        "for-each-ref",
        "--format=%(refname)",
        "refs/lodestone/left/BIL-1",
    ]);
    let file = repo.git(&["show", &format!("{kept}:invoice.py")]);
    assert_eq!(file, "fixed by hand");

    // A folder that somebody deleted is no problem, nor is one that never was.
    std::fs::remove_dir_all(&again.path).unwrap();
    let third = repo.worktree("BIL-1").await;
    assert!(third.path.join("invoice.py").exists());
    Git.remove_worktree(&repo.root, &repo.place("BIL-9"))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_checked_out_branch_is_not_moved() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "a.py", "a\n");
    Git.collect(&tree).await.unwrap();
    Git.commit(&tree, "[lodestone] A").await.unwrap();
    repo.git(&["switch", "--quiet", branch().name()]);
    let before = repo.own();
    for refused in [
        Git.merge(&repo.root, &tree, &branch()).await.unwrap_err(),
        Git.open_branch(&repo.root, &branch()).await.unwrap_err(),
    ] {
        assert!(matches!(refused, GitError::CheckedOut { .. }), "{refused}");
    }
    assert_eq!(repo.own(), before);
}

#[tokio::test]
async fn the_repositorys_hooks_do_not_run() {
    let repo = Repo::new();
    repo.write(
        ".husky/pre-commit",
        "#!/bin/sh\ntouch \"$PWD/hooked\"\nexit 1\n",
    );
    repo.write(".husky/post-checkout", "#!/bin/sh\ntouch \"$PWD/hooked\"\n");
    #[cfg(unix)]
    for hook in ["pre-commit", "post-checkout"] {
        use std::os::unix::fs::PermissionsExt;
        let path = repo.root.join(".husky").join(hook);
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Hooks"]);
    let hooks = repo.root.join(".husky").display().to_string();
    repo.git(&["config", "core.hooksPath", &hooks]);
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "a.py", "a\n");
    Git.collect(&tree).await.unwrap();
    Git.commit(&tree, "[lodestone] A").await.unwrap();
    assert!(!tree.path.join("hooked").exists());
}

#[tokio::test]
async fn a_project_that_cannot_be_worked_on_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let open = |root: PathBuf| async move { Git.open_branch(&root, &branch()).await.unwrap_err() };
    let none = open(dir.path().to_owned()).await;
    assert!(matches!(none, GitError::NoRepository), "{none}");
    run(dir.path(), &["init", "--quiet"]);
    let empty = open(dir.path().to_owned()).await;
    assert!(matches!(empty, GitError::NoCommit), "{empty}");

    let repo = Repo::new();
    repo.write("web/a.js", "a\n");
    let inside = open(repo.root.join("web")).await;
    assert!(matches!(inside, GitError::InsideRepository(_)), "{inside}");
    // An empty name is no name, whatever the computer's own setup says.
    repo.git(&["config", "user.name", ""]);
    let nobody = open(repo.root.clone()).await;
    assert!(matches!(nobody, GitError::NoIdentity), "{nobody}");
}

#[tokio::test]
async fn what_the_checks_left_is_taken_away_and_the_work_stays() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "invoice.txt", "the work\n");
    write(&tree.path, "new.txt", "new\n");
    Git.collect(&tree).await.unwrap();
    write(&tree.path, "invoice.txt", "formatted by a check\n");
    write(&tree.path, "report/out.xml", "x");
    write(&tree.path, "node_modules/left-pad/index.js", "x");
    std::fs::remove_file(tree.path.join("new.txt")).unwrap();

    Git.restore(&tree).await.unwrap();
    let text = |file: &str| std::fs::read_to_string(tree.path.join(file)).unwrap();
    assert_eq!(text("invoice.txt"), "the work\n");
    assert_eq!(text("new.txt"), "new\n");
    assert!(!tree.path.join("report").exists());
    assert!(tree.path.join("node_modules/left-pad/index.js").exists());
}

#[tokio::test]
async fn it_is_known_whether_a_commit_reached_a_branch() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "invoice.py", "# rates\n");
    Git.collect(&tree).await.unwrap();
    let commit = Git.commit(&tree, "Rates").await.unwrap();
    assert!(!Git.is_on_a_branch(&repo.root, &commit).await.unwrap());
    Git.merge(&repo.root, &tree, &branch()).await.unwrap();
    assert!(Git.is_on_a_branch(&repo.root, &commit).await.unwrap());
    let unknown = "0123456789012345678901234567890123456789";
    assert!(!Git.is_on_a_branch(&repo.root, unknown).await.unwrap());
    let nowhere = repo.dir.path().join("gone");
    assert!(Git.is_on_a_branch(&nowhere, &commit).await.is_err());
}

#[tokio::test]
async fn a_worktree_whose_git_was_killed_can_still_be_removed() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "invoice.py", "# half done\n");
    let lock = run(&tree.path, &["rev-parse", "--git-path", "index.lock"]);
    std::fs::write(tree.path.join(lock), "").unwrap();
    Git.remove_worktree(&repo.root, &tree.path).await.unwrap();
    assert!(!tree.path.exists());
    let left = repo.git(&["for-each-ref", "--format=%(refname)", "refs/lodestone/left"]);
    assert_eq!(
        repo.git(&["show", &format!("{left}:invoice.py")]),
        "# half done"
    );
}

#[tokio::test]
async fn looking_at_a_worktree_changes_nothing_in_it() {
    let repo = Repo::new();
    let tree = repo.worktree("BIL-1").await;
    write(&tree.path, "invoice.py", "def total(xs):\n    return 0\n");
    write(&tree.path, "src/new.py", "new\n");
    // Nothing is in the index yet, as while somebody works.
    let before = run(&tree.path, &["status", "--porcelain"]);
    let patch = Git.peek(&tree).await.unwrap();
    for part in ["-    return sum(xs)", "+    return 0", "+++ b/src/new.py"] {
        assert!(patch.contains(part), "{patch}");
    }
    assert_eq!(run(&tree.path, &["status", "--porcelain"]), before);
    let place = run(&tree.path, &["rev-parse", "--git-path", "index"]);
    let folder = tree.path.join(place);
    let files = std::fs::read_dir(folder.parent().unwrap()).unwrap();
    let left = files.filter(|f| {
        let name = f.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with("index.")
    });
    assert_eq!(left.count(), 0, "the copy is gone");
    // Two at once do not disturb each other.
    let (a, b) = tokio::join!(Git.peek(&tree), Git.peek(&tree));
    assert_eq!((a.unwrap(), b.unwrap()), (patch.clone(), patch));
}

#[tokio::test]
async fn a_worktree_is_opened_again_with_the_place_it_began() {
    let repo = Repo::new();
    let place = repo.place("BIL-1");
    let open = || Git.open_worktree(&repo.root, &place);
    // The branch is there, but no worktree.
    let tree = repo.worktree("BIL-2").await;
    assert_eq!(open().await.unwrap(), None);
    // A folder that is not a worktree is none.
    std::fs::create_dir_all(&place).unwrap();
    assert_eq!(open().await.unwrap(), None);
    std::fs::remove_dir(&place).unwrap();

    let made = Git.add_worktree(&repo.root, &place, &tree.base).await;
    let made = made.unwrap();
    write(&place, "a.txt", "a\n");
    run(&place, &["add", "."]);
    run(&place, &["commit", "--quiet", "-m", "By Claude Code"]);
    assert_eq!(open().await.unwrap(), Some(made));
    assert!(Git.peek(&tree).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_commit_is_shown_as_a_patch_also_the_first() {
    let repo = Repo::new();
    let first = repo.git(&["rev-parse", "main"]);
    let patch = Git.show(&repo.root, &first).await.unwrap();
    assert!(patch.starts_with("diff --git a/invoice.py"), "{patch}");
    assert!(patch.contains("+def total(xs):"));
    let missing = Git.show(&repo.root, &"0".repeat(40)).await;
    assert!(missing.is_err());
}

#[tokio::test]
async fn no_program_of_the_repositorys_setup_runs() {
    let repo = Repo::new();
    let ran = repo.dir.path().join("ran");
    let program = repo.dir.path().join("program.sh");
    std::fs::write(
        &program,
        format!("#!/bin/sh\necho x >> '{}'\ncat \"$1\"\n", ran.display()),
    )
    .unwrap();
    let line = format!("sh {}", program.display());
    repo.write(".gitattributes", "*.txt diff=own\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "attributes"]);
    let tree = repo.worktree("BIL-1").await;
    for key in ["diff.own.textconv", "diff.external", "core.fsmonitor"] {
        repo.git(&["config", key, &line]);
    }
    write(&tree.path, "new.txt", "one\n");
    Git.collect(&tree).await.unwrap();
    assert!(Git.diff(&tree).await.unwrap().contains("+one"));
    assert!(Git.peek(&tree).await.unwrap().contains("+one"));
    let commit = Git.commit(&tree, "Add it").await.unwrap();
    assert!(Git
        .show(&repo.root, &commit)
        .await
        .unwrap()
        .contains("+one"));
    assert!(!ran.exists());
}

#[cfg(unix)]
#[tokio::test]
async fn the_files_of_a_commit_are_read_from_git() {
    let repo = Repo::new();
    repo.write(".gitignore", "build/\n");
    repo.write("build/out.txt", "ignored");
    repo.write("docs/a b\té.md", "# Größe\n");
    repo.write("empty.txt", "");
    std::fs::write(repo.root.join("logo.png"), [0x89, b'P', 0, 0xff]).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", repo.root.join("link.txt")).unwrap();
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Second"]);
    // The person goes on. The commit counts, not their folder.
    repo.write("invoice.py", "changed\n");
    repo.write("new.py", "new\n");

    let files = Git.files(&repo.root, "HEAD").await.unwrap();
    let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
    let expected = [
        ".gitignore",
        "docs/a b\té.md",
        "empty.txt",
        "invoice.py",
        "logo.png",
    ];
    assert_eq!(paths, expected);

    let mut ids: Vec<_> = files.iter().map(|f| f.id.clone()).collect();
    ids.insert(1, "0".repeat(40));
    let texts = Git.texts(&repo.root, &ids, 100).await.unwrap();
    let texts: Vec<_> = texts.iter().map(Option::as_deref).collect();
    let python = "def total(xs):\n    return sum(xs)\n";
    let expected = [
        Some("build/\n"),
        None,
        Some("# Größe\n"),
        Some(""),
        Some(python),
        None,
    ];
    assert_eq!(texts, expected);
    assert!(Git.texts(&repo.root, &[], 100).await.unwrap().is_empty());
    // One that is too long leaves the others in their places.
    let short = Git.texts(&repo.root, &ids, 10).await.unwrap();
    let there: Vec<_> = short.iter().map(Option::is_some).collect();
    assert_eq!(there, [true, false, true, true, false, false]);
}

#[tokio::test]
async fn many_long_files_can_be_read_at_once() {
    let repo = Repo::new();
    // More than fits between two programs, in both directions.
    let long = "x".repeat(20_000);
    repo.write("long.txt", &long);
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Long"]);
    let files = Git.files(&repo.root, "HEAD").await.unwrap();
    let id = files.iter().find(|f| f.path == "long.txt").unwrap();
    let ids = vec![id.id.clone(); 4_000];
    let work = Git.texts(&repo.root, &ids, 20_000);
    let limit = std::time::Duration::from_secs(30);
    let texts = tokio::time::timeout(limit, work).await.unwrap().unwrap();
    assert_eq!(texts.len(), 4_000);
    assert!(texts.iter().all(|t| t.as_deref() == Some(long.as_str())));
}

#[tokio::test]
async fn it_is_seen_whether_a_plan_is_in_the_branch_of_the_person() {
    let repo = Repo::new();
    let gone = PlanBranch::new("lodestone/gone").unwrap();
    let both = [branch(), gone];
    let main = repo.git(&["rev-parse", "main"]);
    let (head, tips) = Git.tips(&repo.root, &both).await.unwrap();
    assert_eq!((head, tips.len()), (main.clone(), 0));

    repo.git(&["switch", "--quiet", "--create", branch().name()]);
    repo.write("rate.py", "RATE = 2\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "--quiet", "-m", "Add a rate"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["switch", "--quiet", "main"]);
    let (head, tips) = Git.tips(&repo.root, &both).await.unwrap();
    assert_eq!(head, main);
    assert_eq!(tips, [(branch().name().to_owned(), tip.clone())].into());
    assert!(!Git.is_in(&repo.root, &tip, &head).await.unwrap());

    // As one new commit it is not the same history.
    repo.git(&["merge", "--quiet", "--squash", branch().name()]);
    repo.git(&["commit", "--quiet", "-m", "Add a rate, squashed"]);
    let (head, _) = Git.tips(&repo.root, &both).await.unwrap();
    assert!(!Git.is_in(&repo.root, &tip, &head).await.unwrap());
    repo.git(&["merge", "--quiet", "--no-edit", branch().name()]);
    let (head, _) = Git.tips(&repo.root, &both).await.unwrap();
    assert!(Git.is_in(&repo.root, &tip, &head).await.unwrap());
}

#[tokio::test]
async fn what_git_cannot_say_about_a_plan_is_an_error_and_not_a_no() {
    let repo = Repo::new();
    let nothing = "1".repeat(40);
    let asked = Git.is_in(&repo.root, &nothing, "HEAD").await;
    assert!(asked.is_err());
    let gone = repo.dir.path().join("gone");
    assert!(Git.tips(&gone, &[branch()]).await.is_err());
    let plain = repo.dir.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    assert!(Git.tips(&plain, &[branch()]).await.is_err());
}
