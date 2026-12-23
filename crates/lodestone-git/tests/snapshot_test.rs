//! Snapshots of a worktree in which somebody works, on real repositories in temporary folders.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, UNIX_EPOCH};

use lodestone_git::{ChangeKind, Git, GitError, Merged, PlanBranch, Snapshot, Vcs, Worktree};

/// A repository with one commit, and a worktree of a task beside it.
struct Task {
    _dir: tempfile::TempDir,
    root: PathBuf,
    tree: Worktree,
}

impl Task {
    async fn new() -> Self {
        Self::with(|root| write(root, "invoice.py", "def total(xs):\n    return sum(xs)\n")).await
    }

    /// The files of the first commit are what `fill` writes.
    async fn with(fill: impl Fn(&Path)) -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let root = dir.path().join("billing-api");
        std::fs::create_dir(&root).expect("the test can be set up");
        run(&root, &["init", "--quiet", "--initial-branch=main"]);
        run(&root, &["config", "user.name", "Acme Developer"]);
        run(&root, &["config", "user.email", "dev@acme.example"]);
        fill(&root);
        run(&root, &["add", "."]);
        run(&root, &["commit", "--quiet", "-m", "First"]);
        let tip = Git.open_branch(&root, &branch()).await;
        let tip = tip.expect("the branch can be made");
        let place = dir.path().join("worktrees").join("BIL-1");
        let tree = Git.add_worktree(&root, &place, &tip).await;
        let tree = tree.expect("the worktree can be made");
        Self {
            _dir: dir,
            root,
            tree,
        }
    }

    fn write(&self, file: &str, text: &str) {
        write(&self.tree.path, file, text);
    }

    async fn keep(&self, before: Option<&Snapshot>) -> Snapshot {
        let before = before.map(|s| s.commit.as_str());
        let kept = Git.snapshot(&self.tree, before).await;
        kept.expect("a snapshot can be taken")
    }

    fn git(&self, args: &[&str]) -> String {
        run(&self.tree.path, args)
    }

    /// The text of a file in a snapshot.
    fn read(&self, snapshot: &Snapshot, file: &str) -> String {
        self.git(&["show", &format!("{}:{file}", snapshot.commit)])
    }

    fn files(&self, snapshot: &Snapshot) -> Vec<String> {
        let all = self.git(&["ls-tree", "-r", "--name-only", &snapshot.commit]);
        all.lines().map(str::to_owned).collect()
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

/// Everything in a folder, with the content of its files. Git's own objects are left out.
fn everything_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("it can be read") {
            let path = entry.expect("it can be read").path();
            if path.ends_with(".git/objects") || path.ends_with(".git/worktrees") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                let content = std::fs::read(&path).expect("it can be read");
                found.push((path, content));
            }
        }
    }
    found.sort();
    found
}

#[tokio::test]
async fn each_snapshot_holds_the_files_and_names_what_changed_since_the_one_before() {
    let task = Task::new().await;
    let first = task.keep(None).await;
    assert!(first.files.is_empty(), "nothing changed yet: {first:?}");
    assert_eq!(
        task.git(&["rev-parse", &format!("{}^", first.commit)]),
        task.tree.base
    );

    task.write("invoice.py", "def total(xs):\n    return 0\n");
    task.write("src/rate.py", "RATE = 2\n");
    let second = task.keep(Some(&first)).await;
    assert_eq!(second.files, ["invoice.py", "src/rate.py"]);
    std::fs::remove_file(task.tree.path.join("src/rate.py")).unwrap();
    let third = task.keep(Some(&second)).await;
    assert_eq!(third.files, ["src/rate.py"], "only since the one before");

    assert_eq!(task.read(&second, "src/rate.py"), "RATE = 2");
    assert_eq!(task.files(&third), ["invoice.py"]);
    assert!(task.read(&first, "invoice.py").contains("sum(xs)"));
    let parents = task.git(&["show", "--no-patch", "--format=%P", &third.commit]);
    assert_eq!(parents, task.tree.base, "each stands on the base alone");
}

#[tokio::test]
async fn without_a_change_there_is_no_new_one() {
    let task = Task::new().await;
    task.write("invoice.py", "changed\n");
    let first = task.keep(None).await;
    let again = task.keep(Some(&first)).await;
    assert_eq!((&again.commit, again.files.len()), (&first.commit, 0));
    // Changed and changed back is no change either.
    task.write("invoice.py", "other\n");
    task.write("invoice.py", "changed\n");
    assert_eq!(task.keep(Some(&first)).await.commit, first.commit);
}

#[tokio::test]
async fn one_that_git_does_not_have_any_more_is_compared_with_the_base() {
    let task = Task::new().await;
    task.write("notes.md", "new\n");
    let gone = "1234567890123456789012345678901234567890";
    let kept = Git.snapshot(&task.tree, Some(gone)).await.unwrap();
    assert_eq!(kept.files, ["notes.md"]);
}

#[tokio::test]
async fn the_parent_is_the_base_also_after_a_commit() {
    let task = Task::new().await;
    task.write("invoice.py", "changed\n");
    let before = task.keep(None).await;
    Git.collect(&task.tree).await.unwrap();
    Git.commit(&task.tree, "Change it").await.unwrap();
    assert_eq!(task.keep(Some(&before)).await.commit, before.commit);
    task.write("invoice.py", "changed again\n");
    let after = task.keep(Some(&before)).await;
    let parent = task.git(&["rev-parse", &format!("{}^", after.commit)]);
    assert_eq!(parent, task.tree.base);
    assert_eq!(after.files, ["invoice.py"]);
}

#[tokio::test]
async fn another_base_makes_another_snapshot() {
    let mut task = Task::new().await;
    task.write("invoice.py", "changed\n");
    let before = task.keep(None).await;
    Git.collect(&task.tree).await.unwrap();
    Git.commit(&task.tree, "Change it").await.unwrap();
    // The plan's branch moved on: this work now stands on that of another task.
    let other = task.root.with_file_name("other");
    let other_tree = Git
        .add_worktree(&task.root, &other, &task.tree.base)
        .await
        .unwrap();
    write(&other, "notes.md", "notes\n");
    Git.collect(&other_tree).await.unwrap();
    Git.commit(&other_tree, "Write notes").await.unwrap();
    let merged = Git.merge(&task.root, &other_tree, &branch()).await.unwrap();
    assert!(matches!(merged, Merged::Done(_)));
    let moved = Git.merge(&task.root, &task.tree, &branch()).await.unwrap();
    let Merged::Moved(moved) = moved else {
        panic!("it moved on: {moved:?}");
    };
    task.tree = moved;
    let after = task.keep(Some(&before)).await;
    assert_eq!(after.files, ["notes.md"]);
    let parent = task.git(&["rev-parse", &format!("{}^", after.commit)]);
    assert_eq!(parent, task.tree.base);
}

#[tokio::test]
async fn the_persons_folder_index_and_branches_stay_as_they_are() {
    let task = Task::new().await;
    // Work in progress, staged and not, and a file git does not know.
    write(&task.root, "invoice.py", "staged\n");
    run(&task.root, &["add", "."]);
    write(&task.root, "invoice.py", "not staged\n");
    write(&task.root, "notes.txt", "mine\n");
    let look = || {
        // Every file with its content: the person's own, their index and all their refs.
        let files = everything_in(&task.root);
        let asked: [&[&str]; 4] = [
            &["status", "--porcelain"],
            &["for-each-ref"],
            &["log", "--all", "--format=%H %s"],
            &["stash", "list"],
        ];
        (files, asked.map(|args| run(&task.root, args)))
    };
    let before = look();
    task.git(&["add", "."]);
    let index = task.git(&["rev-parse", "--git-path", "index"]);
    let index_before = std::fs::read(&index).unwrap();
    let head = task.git(&["rev-parse", "HEAD"]);

    let mut last = None;
    for text in ["one\n", "two\n", "three\n"] {
        task.write("invoice.py", text);
        last = Some(task.keep(last.as_ref()).await);
    }
    assert_eq!(look(), before);
    // Nor does the session see anything of it.
    assert_eq!(std::fs::read(&index).unwrap(), index_before);
    assert_eq!(task.git(&["rev-parse", "HEAD"]), head);
    let folder = Path::new(&index).parent().unwrap();
    let copies = std::fs::read_dir(folder).unwrap().filter(|f| {
        let name = f.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with("index.")
    });
    assert_eq!(copies.count(), 0, "the copies are gone");
}

#[tokio::test]
async fn snapshots_live_as_long_as_the_worktree() {
    let task = Task::new().await;
    task.write("invoice.py", "one\n");
    let one = task.keep(None).await;
    task.write("invoice.py", "two\n");
    let two = task.keep(Some(&one)).await;
    // Git throws away what has no name.
    run(&task.root, &["gc", "--quiet", "--prune=now"]);
    assert_eq!(task.read(&one, "invoice.py"), "one");
    assert_eq!(task.read(&two, "invoice.py"), "two");

    Git.remove_worktree(&task.root, &task.tree.path)
        .await
        .unwrap();
    run(&task.root, &["reflog", "expire", "--expire=now", "--all"]);
    run(&task.root, &["gc", "--quiet", "--prune=now"]);
    let is_there = |commit: &str| {
        let found = Command::new("git")
            .args(["cat-file", "-e", commit])
            .current_dir(&task.root)
            .output();
        found.unwrap().status.success()
    };
    assert!(!is_there(&one.commit) && !is_there(&two.commit));
}

#[tokio::test]
async fn what_git_does_not_keep_is_not_in_it() {
    let task = Task::with(|root| write(root, ".gitignore", "*.log\nbuild/\n")).await;
    for file in [
        "a.log",
        "build/out.bin",
        "node_modules/pad/index.js",
        "web/node_modules/pad/index.js",
        "src/__pycache__/a.pyc",
        "src/a.py",
    ] {
        task.write(file, "x\n");
    }
    // One repository inside without a commit, and one with.
    for inner in ["inner", "vendor/tool"] {
        task.write(&format!("{inner}/readme.md"), "x\n");
        run(&task.tree.path.join(inner), &["init", "--quiet"]);
    }
    let tool = task.tree.path.join("vendor/tool");
    run(&tool, &["add", "."]);
    let who = ["-c", "user.name=A", "-c", "user.email=a@acme.example"];
    run(
        &tool,
        &[&who[..], &["commit", "--quiet", "-m", "x"]].concat(),
    );
    let kept = task.keep(None).await;
    assert_eq!(kept.files, ["src/a.py"]);
    assert_eq!(task.files(&kept), [".gitignore", "src/a.py"]);
}

#[tokio::test]
async fn a_change_of_the_same_length_in_the_same_second_is_seen() {
    let second = |file: &Path| {
        let changed = std::fs::metadata(file).unwrap().modified().unwrap();
        changed.duration_since(UNIX_EPOCH).unwrap().as_secs()
    };
    for _ in 0..20 {
        let task = Task::new().await;
        let file = task.tree.path.join("invoice.py");
        let index = task.git(&["rev-parse", "--git-path", "index"]);
        let made = second(&file);
        task.write("invoice.py", "def total(xs):\n    return max(xs)\n");
        if (second(Path::new(&index)), second(&file)) != (made, made) {
            continue;
        }
        tokio::time::sleep(Duration::from_millis(1100)).await;
        assert_eq!(task.keep(None).await.files, ["invoice.py"]);
        return;
    }
    panic!("the file never changed in the second in which it was made");
}

#[tokio::test]
async fn a_folder_can_become_a_file_and_everything_can_be_deleted() {
    let task = Task::with(|root| {
        write(root, "src/a.py", "a\n");
        write(root, "notes", "a file\n");
    })
    .await;
    std::fs::remove_dir_all(task.tree.path.join("src")).unwrap();
    std::fs::remove_file(task.tree.path.join("notes")).unwrap();
    let empty = task.keep(None).await;
    assert_eq!(empty.files, ["notes", "src/a.py"]);
    assert!(task.files(&empty).is_empty());
    task.write("src", "now a file\n");
    task.write("notes/a.md", "now a folder\n");
    let swapped = task.keep(Some(&empty)).await;
    assert_eq!(task.files(&swapped), ["notes/a.md", "src"]);
}

#[cfg(unix)]
#[tokio::test]
async fn links_modes_and_odd_names_are_kept() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{symlink, PermissionsExt};
    let task = Task::new().await;
    let first = task.keep(None).await;
    let file = task.tree.path.join("invoice.py");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    symlink("/nowhere/at all", task.tree.path.join("link")).unwrap();
    let names = [
        " two words.md",
        "a\nb.md",
        "é \"q\".md",
        ":(top)x",
        "-n",
        "*.md",
    ];
    names.iter().for_each(|name| task.write(name, "x\n"));
    let raw = task
        .tree
        .path
        .join(std::ffi::OsStr::from_bytes(b"caf\xe9.md"));
    std::fs::write(raw, "x\n").unwrap();

    let kept = task.keep(Some(&first)).await;
    let odd = ["invoice.py", "link", "caf\u{fffd}.md"];
    let mut expected: Vec<&str> = names.into_iter().chain(odd).collect();
    let mut files = kept.files.clone();
    expected.sort_unstable();
    files.sort_unstable();
    assert_eq!(files, expected);
    let modes = task.git(&["ls-tree", &kept.commit, "invoice.py", "link"]);
    assert!(
        modes.contains("100755") && modes.contains("120000"),
        "{modes}"
    );
    assert_eq!(task.read(&kept, "link"), "/nowhere/at all");
}

#[tokio::test]
async fn a_lock_of_the_session_is_not_in_the_way() {
    let task = Task::new().await;
    let lock = task.git(&["rev-parse", "--git-path", "index.lock"]);
    std::fs::write(&lock, "").unwrap();
    task.write("invoice.py", "changed\n");
    assert_eq!(task.keep(None).await.files, ["invoice.py"]);
    assert!(Path::new(&lock).exists(), "it is not ours");
}

#[tokio::test]
async fn files_that_come_and_go_meanwhile_do_not_stop_it() {
    let task = Task::new().await;
    task.write("invoice.py", "changed\n");
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (over, folder) = (done.clone(), task.tree.path.clone());
    let busy = std::thread::spawn(move || {
        let mut number = 0;
        while !over.load(std::sync::atomic::Ordering::Relaxed) {
            number += 1;
            let file = folder.join(format!("tmp-{}", number % 50));
            std::fs::write(&file, number.to_string()).unwrap();
            let old = folder.join(format!("tmp-{}", (number + 25) % 50));
            let _ = std::fs::remove_file(old);
            // As fast as a build, not as fast as the computer can.
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let mut kept = Vec::new();
    for _ in 0..20 {
        kept.push(Git.snapshot(&task.tree, None).await);
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    busy.join().unwrap();
    let failed: Vec<&GitError> = kept.iter().filter_map(|k| k.as_ref().err()).collect();
    assert!(failed.is_empty(), "{failed:?}");
}

/// Every file of a worktree with its content, whether it can be run and whether it is a link.
#[cfg(unix)]
fn all_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>, (bool, bool))> {
    let files = everything_in(folder).into_iter();
    let files = files.filter(|(path, _)| !path.ends_with(".git"));
    // Git keeps only whether a file can be run.
    let mode = |path: &Path| {
        use std::os::unix::fs::PermissionsExt;
        let about = path.symlink_metadata().expect("it can be read");
        (about.permissions().mode() & 0o100 != 0, about.is_symlink())
    };
    files
        .map(|(p, content)| (p.clone(), content, mode(&p)))
        .collect()
}

#[cfg(unix)]
#[tokio::test]
async fn going_back_and_forward_again_restores_every_byte() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let task = Task::with(|root| {
        write(root, "invoice.py", "def total(xs):\n    return sum(xs)\n");
        write(root, "old/deep/a.py", "a\n");
        write(root, "notes", "a file\n");
        write(root, ".gitignore", "*.log\n");
    })
    .await;
    let path = &task.tree.path;
    task.write("here before.log", "ignored\n");
    task.write("invoice.py", "one\r\n");
    task.write("src/a.py", "a\n");
    task.write(".env", "PLACE=here\n");
    let one = task.keep(None).await;
    let first = all_in(path);

    std::fs::remove_dir_all(path.join("old")).unwrap();
    task.write("old", "now a file\n");
    std::fs::remove_file(path.join("notes")).unwrap();
    task.write("notes/a\nb.md", "now a folder\n");
    std::fs::write(path.join("invoice.py"), [0, 159, 146, 150]).unwrap();
    let executable = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(path.join("src/a.py"), executable).unwrap();
    symlink("src/a.py", path.join("link")).unwrap();
    // This was kept before, so it is not lost when it is ignored now.
    task.write(".gitignore", "*.log\n.env\n");
    task.write(".env", "PLACE=there\n");
    // This is ignored from its beginning, so no snapshot has it.
    task.write(".gitignore", "*.log\n.env\n/build 1\n");
    task.write("build 1/out", "built\n");
    let two = task.keep(Some(&one)).await;
    assert!(two.files.contains(&".env".to_owned()), "{two:?}");
    let second = all_in(path);

    for _ in 0..2 {
        let back = Git
            .go_to(&task.tree, &two.commit, &one.commit)
            .await
            .unwrap();
        assert_eq!(back, task.tree);
        assert_eq!(all_in(path), first);
        let same = task.keep(Some(&one)).await;
        assert_eq!(
            same.commit, one.commit,
            "the files are those of the snapshot"
        );
        Git.go_to(&task.tree, &one.commit, &two.commit)
            .await
            .unwrap();
        assert_eq!(all_in(path), second);
    }
    // What is ignored is still not in the task's commit.
    let changes = Git.collect(&task.tree).await.unwrap();
    assert!(changes.iter().all(|c| c.path != ".env"), "{changes:?}");
    assert!(changes.iter().any(|c| c.path == "link"));
}

#[tokio::test]
async fn going_back_leaves_the_persons_folder_and_branches_alone() {
    let task = Task::new().await;
    write(&task.root, "invoice.py", "mine\n");
    task.write("invoice.py", "one\n");
    let one = task.keep(None).await;
    // The session did what it must not do: a branch of its own, a commit, and it left a lock.
    task.git(&["checkout", "--quiet", "-b", "feature"]);
    task.git(&["add", "."]);
    task.git(&["commit", "--quiet", "-m", "Mine"]);
    task.write("invoice.py", "two\n");
    let lock = task.git(&["rev-parse", "--git-path", "index.lock"]);
    std::fs::write(&lock, "").unwrap();
    let look = || {
        let refs = run(&task.root, &["for-each-ref"]);
        (everything_in(&task.root), refs)
    };
    let before = look();
    Git.go_to(&task.tree, &one.commit, &one.commit)
        .await
        .unwrap();
    assert_eq!(look(), before);
    let text = std::fs::read_to_string(task.tree.path.join("invoice.py"));
    assert_eq!(text.unwrap(), "one\n");
    assert_eq!(task.git(&["rev-parse", "HEAD"]), task.tree.base);
    Git.collect(&task.tree).await.unwrap();
    let commit = Git.commit(&task.tree, "Change it").await.unwrap();
    let parent = task.git(&["rev-parse", &format!("{commit}^")]);
    assert_eq!(parent, task.tree.base);
}

#[tokio::test]
async fn a_snapshot_comes_back_with_the_base_it_had() {
    let mut task = Task::new().await;
    let old = task.tree.clone();
    task.write("invoice.py", "one\n");
    let one = task.keep(None).await;
    Git.collect(&task.tree).await.unwrap();
    Git.commit(&task.tree, "Change it").await.unwrap();
    let other = task.root.with_file_name("other");
    let other = Git.add_worktree(&task.root, &other, &old.base).await;
    let other = other.unwrap();
    write(&other.path, "notes.md", "notes\n");
    Git.collect(&other).await.unwrap();
    Git.commit(&other, "Write notes").await.unwrap();
    Git.merge(&task.root, &other, &branch()).await.unwrap();
    let moved = Git.merge(&task.root, &task.tree, &branch()).await.unwrap();
    let Merged::Moved(moved) = moved else {
        panic!("it moved on: {moved:?}");
    };
    assert!(task.tree.path.join("notes.md").exists());
    task.tree = moved;

    let back = Git
        .go_to(&task.tree, &one.commit, &one.commit)
        .await
        .unwrap();
    assert_eq!(back, old);
    assert!(!back.path.join("notes.md").exists());
    let opened = Git.open_worktree(&task.root, &back.path).await.unwrap();
    assert_eq!(opened, Some(old));
    // Its commit still comes on top of the other one.
    let changes = Git.collect(&back).await.unwrap();
    let paths: Vec<_> = changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(
        paths,
        ["invoice.py"],
        "not that it deletes the other's file"
    );
    Git.commit(&back, "Change it").await.unwrap();
    let again = Git.merge(&task.root, &back, &branch()).await.unwrap();
    assert!(matches!(again, Merged::Moved(_)), "{again:?}");
}

#[tokio::test]
async fn what_is_not_kept_any_more_changes_nothing() {
    let task = Task::new().await;
    task.write("invoice.py", "one\n");
    let gone = "1234567890123456789012345678901234567890";
    assert!(Git.go_to(&task.tree, gone, gone).await.is_err());
    let text = std::fs::read_to_string(task.tree.path.join("invoice.py"));
    assert_eq!(text.unwrap(), "one\n");
}

#[tokio::test]
async fn two_snapshots_are_compared_file_by_file() {
    let task = Task::new().await;
    task.write("a.py", "a\n");
    let one = task.keep(None).await;
    std::fs::remove_file(task.tree.path.join("a.py")).unwrap();
    task.write("b.py", "b\n");
    task.write("invoice.py", "two\n");
    let two = task.keep(Some(&one)).await;
    let changes = Git.compare(&task.tree, &one.commit, &two.commit).await;
    let told: Vec<_> = changes
        .unwrap()
        .into_iter()
        .map(|c| (c.path, c.kind))
        .collect();
    let expected = [
        ("a.py".to_owned(), ChangeKind::Deleted),
        ("b.py".to_owned(), ChangeKind::Added),
        ("invoice.py".to_owned(), ChangeKind::Modified),
    ];
    assert_eq!(told, expected);
}

/// How long a snapshot takes in a large project. Run it with `--ignored --nocapture --release`.
#[tokio::test]
#[ignore = "only measures"]
async fn how_long_a_snapshot_takes() {
    let task = Task::with(|root| {
        for n in 0..20_000 {
            let text = format!("def f{n}():\n    return {n}\n").repeat(40);
            write(root, &format!("src/p{}/q{}/f{n}.py", n % 100, n % 7), &text);
        }
    })
    .await;
    let mut last = task.keep(None).await;
    for changed in [1, 1, 1, 100, 1_000] {
        for n in 0..changed {
            let file = format!("src/p{}/q{}/f{n}.py", n % 100, n % 7);
            task.write(&file, &format!("changed {:?}\n", Instant::now()));
        }
        let began = Instant::now();
        last = task.keep(Some(&last)).await;
        println!("{} files changed: {:?}", last.files.len(), began.elapsed());
    }
    let began = Instant::now();
    task.keep(Some(&last)).await;
    println!("nothing changed: {:?}", began.elapsed());
}

#[tokio::test]
async fn an_ignored_file_in_the_way_is_not_lost() {
    let task = Task::new().await;
    task.write("out.txt", "one\n");
    let one = task.keep(None).await;
    // The file goes away and is ignored from now on; then it is made again.
    std::fs::remove_file(task.tree.path.join("out.txt")).unwrap();
    task.write(".gitignore", "out.txt\n");
    let two = task.keep(Some(&one)).await;
    task.write("out.txt", "precious\n");
    let three = task.keep(Some(&two)).await;
    Git.go_to(&task.tree, &three.commit, &one.commit)
        .await
        .unwrap();
    Git.go_to(&task.tree, &one.commit, &three.commit)
        .await
        .unwrap();
    let text = std::fs::read_to_string(task.tree.path.join("out.txt"));
    assert_eq!(text.ok().as_deref(), Some("precious\n"));
}

/// A project with a submodule, and a person whose git follows submodules by itself.
#[tokio::test]
async fn going_back_works_when_the_persons_git_follows_submodules() {
    for (recurse, inside) in [("false", false), ("true", false), ("true", true)] {
        let task = Task::new().await;
        let lib = task.root.with_file_name("lib");
        std::fs::create_dir(&lib).unwrap();
        run(&lib, &["init", "--quiet", "--initial-branch=main"]);
        write(&lib, "l.py", "l\n");
        run(&lib, &["add", "."]);
        let who = ["-c", "user.name=A", "-c", "user.email=a@acme.example"];
        run(
            &lib,
            &[&who[..], &["commit", "--quiet", "-m", "x"]].concat(),
        );
        let from = lib.to_str().unwrap();
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            from,
            "lib",
        ];
        run(&task.root, &add);
        run(&task.root, &["commit", "--quiet", "-m", "sub"]);
        run(&task.root, &["config", "submodule.recurse", recurse]);
        let head = run(&task.root, &["rev-parse", "HEAD"]);
        let place = task.root.with_file_name("wt");
        let tree = Git.add_worktree(&task.root, &place, &head).await.unwrap();
        let one = Git.snapshot(&tree, None).await.unwrap();
        write(&place, "n.py", "n\n");
        if inside {
            write(&place, "lib/in.py", "n\n");
        }
        // What every task does, also before there were checkpoints.
        Git.collect(&tree).await.unwrap();
        Git.restore(&tree).await.unwrap();
        let two = Git.snapshot(&tree, Some(&one.commit)).await.unwrap();
        let gone = Git.go_to(&tree, &two.commit, &one.commit).await;
        assert!(gone.is_ok(), "submodule.recurse={recurse}: {gone:?}");
        assert!(!place.join("n.py").exists());

        // The way into the plan's branch takes away what the checks left.
        Git.go_to(&tree, &one.commit, &two.commit).await.unwrap();
        Git.collect(&tree).await.unwrap();
        Git.commit(&tree, "BIL-1").await.unwrap();
        write(&place, "left.log", "x\n");
        let head = run(&task.root, &["rev-parse", branch().name()]);
        assert_ne!(head, tree.base, "so the commit is rebased");
        let merged = Git.merge(&task.root, &tree, &branch()).await;
        assert!(merged.is_ok(), "submodule.recurse={recurse}: {merged:?}");
        assert!(!place.join("left.log").exists());
    }
}

/// Goes back to `one` and forward again to `two`.
async fn there_and_back(task: &Task, two: &Snapshot, one: &Snapshot) {
    let back = Git.go_to(&task.tree, &two.commit, &one.commit).await;
    back.expect("it goes back");
    let forward = Git.go_to(&task.tree, &one.commit, &two.commit).await;
    forward.expect("it goes forward");
}

#[cfg(unix)]
#[tokio::test]
async fn ignored_folders_and_files_in_the_way_of_each_other_are_not_lost() {
    let task = Task::with(|root| write(root, ".gitignore", "a\nb\n")).await;
    let path = &task.tree.path;
    std::fs::remove_file(path.join(".gitignore")).unwrap();
    task.write("a", "kept\n");
    task.write("b/deep/kept", "kept\n");
    let one = task.keep(None).await;
    std::fs::remove_file(path.join("a")).unwrap();
    std::fs::remove_dir_all(path.join("b")).unwrap();
    task.write("before", "a snapshot without the two\n");
    let between = task.keep(Some(&one)).await;
    // The other way round, and ignored from the beginning.
    task.write(".gitignore", "a\nb\n");
    task.write("a/deep/own", "own\n");
    task.write("b", "own\n");
    let two = task.keep(Some(&between)).await;
    let second = all_in(path);
    for _ in 0..2 {
        there_and_back(&task, &two, &one).await;
        assert_eq!(all_in(path), second);
    }
}

#[tokio::test]
async fn a_repository_in_the_way_is_not_taken_away() {
    let task = Task::new().await;
    task.write("lib", "a file\n");
    let one = task.keep(None).await;
    std::fs::remove_file(task.tree.path.join("lib")).unwrap();
    let between = task.keep(Some(&one)).await;
    task.write(".gitignore", "lib\n");
    let lib = task.tree.path.join("lib/inner");
    write(&lib, "l.py", "l\n");
    run(&lib, &["init", "--quiet"]);
    let two = task.keep(Some(&between)).await;
    let who = ["-c", "user.name=A", "-c", "user.email=a@acme.example"];
    for commits in [false, true] {
        if commits {
            run(&lib, &["add", "."]);
            let commit = ["commit", "--quiet", "-m", "x"];
            run(&lib, &[&who[..], &commit].concat());
        }
        let before = everything_in(&task.tree.path);
        let refused = Git.go_to(&task.tree, &two.commit, &one.commit).await;
        let why = refused.unwrap_err().to_string();
        assert!(why.contains("lib"), "{why}");
        assert_eq!(everything_in(&task.tree.path), before);
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn names_that_are_no_text_go_back_and_forward_too() {
    use std::os::unix::ffi::OsStrExt;
    let task = Task::new().await;
    let path = &task.tree.path;
    let name = |text: &[u8]| path.join(std::ffi::OsStr::from_bytes(text));
    std::fs::write(name(b"kept \xff"), "kept\n").unwrap();
    let one = task.keep(None).await;
    task.write(".gitignore", "own*\nkept*\n");
    std::fs::write(name(b"own \xe9"), "own\n").unwrap();
    let two = task.keep(Some(&one)).await;
    assert_eq!(task.files(&two).len(), 3, "what was kept before still is");
    let second = all_in(path);
    there_and_back(&task, &two, &one).await;
    assert_eq!(all_in(path), second);

    // A repository inside with such a name is left out as every other.
    let inner = name(b"inner \xfe");
    std::fs::create_dir(&inner).unwrap();
    run(&inner, &["init", "--quiet"]);
    assert!(task.keep(Some(&two)).await.files.is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn a_project_that_is_checked_out_in_part_can_be_worked_on() {
    let task = Task::with(|root| {
        write(root, "in/a.py", "a\n");
        write(root, "out/b.py", "b\n");
    })
    .await;
    run(&task.root, &["sparse-checkout", "set", "in"]);
    let tip = run(&task.root, &["rev-parse", "HEAD"]);
    let place = task.root.with_file_name("part");
    let tree = Git.add_worktree(&task.root, &place, &tip).await.unwrap();
    assert!(!place.join("out").exists(), "it is a part here too");
    let one = Git.snapshot(&tree, None).await.unwrap();
    write(&place, "in/a.py", "changed\n");
    write(&place, "out/new.py", "new\n");
    let two = Git.snapshot(&tree, Some(&one.commit)).await.unwrap();
    assert_eq!(two.files, ["in/a.py", "out/new.py"]);
    let second = all_in(&place);
    Git.go_to(&tree, &two.commit, &one.commit).await.unwrap();
    assert!(!place.join("out/new.py").exists());
    Git.go_to(&tree, &one.commit, &two.commit).await.unwrap();
    assert_eq!(all_in(&place), second);

    // The same for what every task does.
    assert_eq!(Git.collect(&tree).await.unwrap().len(), 2);
    std::fs::remove_file(place.join("out/new.py")).unwrap();
    Git.restore(&tree).await.unwrap();
    assert_eq!(all_in(&place), second);
    let commit = Git.commit(&tree, "BIL-1").await.unwrap();
    let changed = ["diff", "--name-only", &tip, &commit];
    assert_eq!(run(&place, &changed), "in/a.py\nout/new.py");
}

/// A task with two folders that only its second snapshot ignores.
async fn with_two_ignored() -> (Task, Snapshot, Snapshot) {
    let task = Task::new().await;
    let one = task.keep(None).await;
    task.write(".gitignore", "/cache\n/local\n");
    task.write("cache/a", "a\n");
    task.write("local/b", "b\n");
    let two = task.keep(Some(&one)).await;
    (task, one, two)
}

#[cfg(unix)]
#[tokio::test]
async fn a_second_try_after_half_of_the_files_were_taken_away_forgets_none() {
    use std::os::unix::fs::PermissionsExt;
    let (task, one, two) = with_two_ignored().await;
    let second = all_in(&task.tree.path);
    // Nothing can be taken away from this one, so it stops in the middle.
    let local = task.tree.path.join("local");
    let may = |mode| std::fs::set_permissions(&local, std::fs::Permissions::from_mode(mode));
    may(0o555).unwrap();
    let stopped = Git.go_to(&task.tree, &two.commit, &one.commit).await;
    may(0o755).unwrap();
    assert!(stopped.is_err());
    assert!(!task.tree.path.join("cache").exists() && local.join("b").exists());
    there_and_back(&task, &two, &one).await;
    assert_eq!(all_in(&task.tree.path), second);
}

#[cfg(unix)]
#[tokio::test]
async fn a_second_try_keeps_what_the_first_one_did_not_get_to() {
    let (task, one, two) = with_two_ignored().await;
    let second = all_in(&task.tree.path);
    // Lodestone was killed when the files were there, and nothing else was done yet.
    task.git(&["add", "--all"]);
    let files = format!("{}^{{tree}}", one.commit);
    let on_the_way = "refs/worktree/lodestone-on-the-way";
    task.git(&["update-ref", on_the_way, &two.commit]);
    task.git(&["read-tree", "--reset", "-u", &files]);
    there_and_back(&task, &two, &one).await;
    assert_eq!(all_in(&task.tree.path), second);
}

#[cfg(unix)]
#[tokio::test]
async fn what_was_deleted_in_the_meantime_does_not_come_back() {
    let (task, one, two) = with_two_ignored().await;
    there_and_back(&task, &two, &one).await;
    std::fs::remove_dir_all(task.tree.path.join("cache")).unwrap();
    task.write("local/b", "newer\n");
    let second = all_in(&task.tree.path);
    there_and_back(&task, &two, &one).await;
    assert_eq!(all_in(&task.tree.path), second);
}

#[cfg(unix)]
#[tokio::test]
async fn it_works_with_whatever_the_person_has_set() {
    let settings = [
        ("submodule.recurse", "true"),
        ("core.safecrlf", "true"),
        ("core.splitIndex", "true"),
        ("core.untrackedCache", "true"),
        ("core.sparseCheckout", "true"),
        ("feature.manyFiles", "true"),
        ("index.version", "4"),
        ("index.skipHash", "true"),
        ("clean.requireForce", "true"),
        ("checkout.workers", "4"),
        ("diff.ignoreSubmodules", "all"),
        ("diff.renames", "copies"),
        ("status.showUntrackedFiles", "no"),
        ("rebase.autoSquash", "true"),
        ("commit.verbose", "true"),
        ("color.ui", "always"),
    ];
    let task = Task::with(|root| {
        write(root, ".gitattributes", "*.txt text\n");
        write(root, "a.py", "a\n");
    })
    .await;
    for (name, value) in settings {
        run(&task.root, &["config", name, value]);
    }
    let one = task.keep(None).await;
    task.write("lines.txt", "one\r\ntwo\n");
    task.write("b/new.py", "new\n");
    task.write(".gitignore", "own\n");
    task.write("own", "own\n");
    let two = task.keep(Some(&one)).await;
    assert_eq!(two.files.len(), 3);
    there_and_back(&task, &two, &one).await;
    let own = std::fs::read_to_string(task.tree.path.join("own"));
    assert_eq!(own.unwrap(), "own\n");
    assert_eq!(Git.collect(&task.tree).await.unwrap().len(), 3);
    Git.restore(&task.tree).await.unwrap();
    Git.commit(&task.tree, "BIL-1").await.unwrap();
    let merged = Git.merge(&task.root, &task.tree, &branch()).await;
    assert!(matches!(merged, Ok(Merged::Done(_))), "{merged:?}");
}
