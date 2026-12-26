//! Merges with conflicts, their undo and getting from a remote, on invented repositories in temporary folders.

use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_domain::conflicts::{Decision, Pick};
use lodestone_domain::walk::FileSort;
use lodestone_git::{
    Clash, Git, GitError, MergeTry, Merged, PlanBranch, Prepared, Source, Vcs, Worktree,
};

fn run(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_owned()
}

fn write(root: &Path, file: &str, text: &str) {
    std::fs::write(root.join(file), text).expect("it can be written");
}

fn commit(root: &Path, message: &str) {
    run(root, &["add", "--all"]);
    run(root, &["commit", "--quiet", "-m", message]);
}

fn named(name: &str) -> PlanBranch {
    PlanBranch::new(name).expect("a fine name")
}

/// Everything of the user's that a refused or open merge must not touch.
fn own(root: &Path) -> String {
    let asked: [&[&str]; 4] = [
        &["for-each-ref"],
        &["status", "--porcelain"],
        &["diff"],
        &["symbolic-ref", "HEAD"],
    ];
    asked.map(|args| run(root, args)).join("\n")
}

/// `main` and `feat/rates` both changed two places of `rate.py`, and `main` deleted `old.py`, which the other one changed. The
/// folder is on `main`.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let root = dir.path().join("billing-api");
    std::fs::create_dir(&root).expect("the test can be set up");
    run(&root, &["init", "--quiet", "--initial-branch=main"]);
    run(&root, &["config", "user.name", "Acme Developer"]);
    run(&root, &["config", "user.email", "dev@acme.example"]);
    let rate = |a: &str, b: &str| format!("rate = {a}\n\n# one\n# two\n# three\n\nround = {b}\n");
    write(&root, "rate.py", &rate("1", "0"));
    write(&root, "old.py", "old\n");
    commit(&root, "First");
    run(&root, &["switch", "--quiet", "--create", "feat/rates"]);
    write(&root, "rate.py", &rate("2", "2"));
    write(&root, "old.py", "old and new\n");
    write(&root, "added.py", "added\n");
    commit(&root, "Rates");
    run(&root, &["switch", "--quiet", "main"]);
    write(&root, "rate.py", &rate("3", "3"));
    std::fs::remove_file(root.join("old.py")).expect("the test can be set up");
    commit(&root, "Other rates");
    (dir, root)
}

async fn clash(root: &Path, source: &Source) -> Clash {
    match Git.merge_source(root, source, &named("main")).await {
        Ok(MergeTry::Clash(clash)) => clash,
        other => panic!("{other:?}"),
    }
}

fn pick(path: &str, number: u32, pick: Pick) -> Decision {
    let path = path.into();
    Decision { path, number, pick }
}

#[tokio::test]
async fn a_merge_with_conflicts_changes_nothing_until_all_is_decided_and_can_be_undone() {
    let (_dir, root) = project();
    let main = named("main");
    let source = Source::branch(&named("feat/rates"));
    // A file that git does not know is the user's own, and in nobody's way.
    write(&root, "notes.txt", "mine\n");
    let before = own(&root);
    let clash = clash(&root, &source).await;
    let places: Vec<_> = clash
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.places().count()))
        .collect();
    assert_eq!(places, [("old.py", 1), ("rate.py", 2)]);
    let first = clash.files[1].places().next().unwrap();
    assert_eq!(
        (
            first.base.as_str(),
            first.ours.as_str(),
            first.theirs.as_str()
        ),
        ("rate = 1\n", "rate = 3\n", "rate = 2\n")
    );
    assert_eq!(own(&root), before);

    let seen = (clash.ours.as_str(), clash.theirs.as_str());
    let mut decisions = vec![
        pick("rate.py", 0, Pick::Theirs),
        pick("rate.py", 1, Pick::Own("round = 5".into())),
    ];
    let half = Git.merge_decided(&root, &source, &main, seen, &decisions);
    assert!(half.await.is_err(), "one place is still open");
    assert_eq!(own(&root), before);

    decisions.push(pick("old.py", 0, Pick::Ours));
    let merge = Git.merge_decided(&root, &source, &main, seen, &decisions);
    let merge = merge.await.unwrap();
    assert_eq!(run(&root, &["rev-parse", "main"]), merge);
    let text = std::fs::read_to_string(root.join("rate.py")).unwrap();
    assert_eq!(text, "rate = 2\n\n# one\n# two\n# three\n\nround = 5\n");
    assert!(!root.join("old.py").exists() && root.join("added.py").exists());
    assert_eq!(run(&root, &["status", "--porcelain"]), "?? notes.txt");

    // What was written since then stays. Where the merge changed the same file, nothing is undone.
    write(&root, "rate.py", "mine\n");
    let undo = Git.undo_merge(&root, &main, &merge).await.unwrap_err();
    assert!(undo.to_string().contains("nothing") || undo.to_string().contains("not undone"));
    assert_eq!(
        std::fs::read_to_string(root.join("rate.py")).unwrap(),
        "mine\n"
    );
    assert_eq!(run(&root, &["rev-parse", "main"]), merge);
    run(&root, &["restore", "rate.py"]);
    Git.undo_merge(&root, &main, &merge).await.unwrap();
    assert_eq!(run(&root, &["rev-parse", "main"]), clash.ours);
    assert_eq!(run(&root, &["status", "--porcelain"]), "?? notes.txt");
    assert!(!root.join("added.py").exists());
    let kept = format!("refs/lodestone/left/merges/{merge}");
    assert_eq!(run(&root, &["rev-parse", &kept]), merge);
}

#[tokio::test]
async fn a_merge_does_not_write_over_work_that_is_not_committed() {
    let (_dir, root) = project();
    let main = named("main");
    let source = Source::branch(&named("feat/rates"));
    let clash = clash(&root, &source).await;
    let seen = (clash.ours.as_str(), clash.theirs.as_str());
    let decisions = [
        pick("rate.py", 0, Pick::Theirs),
        pick("rate.py", 1, Pick::Theirs),
        pick("old.py", 0, Pick::Theirs),
    ];
    let refused = async |why: &str| {
        let before = own(&root);
        let done = Git.merge_decided(&root, &source, &main, seen, &decisions);
        let error = done.await.unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
        assert_eq!(own(&root), before);
    };
    write(&root, "rate.py", "mine\n");
    refused("not committed").await;
    run(&root, &["restore", "rate.py"]);
    // Also a file that git was told to ignore.
    std::fs::write(root.join(".git/info/exclude"), "added.py\n").unwrap();
    write(&root, "added.py", "mine\n");
    refused("added.py").await;
    assert_eq!(
        std::fs::read_to_string(root.join("added.py")).unwrap(),
        "mine\n"
    );
    std::fs::remove_file(root.join("added.py")).unwrap();
    // The branch went on since the user looked.
    write(&root, "more.py", "x\n");
    commit(&root, "More");
    refused("new commits").await;
}

#[tokio::test]
async fn the_newest_commits_come_from_the_remote_and_a_pushed_merge_is_not_undone() {
    let (dir, root) = project();
    run(dir.path(), &["init", "--quiet", "--bare", "shared.git"]);
    let bare = dir.path().join("shared.git");
    let address = bare.display().to_string();
    run(&root, &["remote", "add", "origin", &address]);
    run(&root, &["push", "--quiet", "origin", "main"]);
    // Somebody else pushes.
    let other = dir.path().join("other");
    let to = other.display().to_string();
    run(
        dir.path(),
        &["clone", "--quiet", "--branch=main", &address, &to],
    );
    run(&other, &["config", "user.name", "Other"]);
    run(&other, &["config", "user.email", "other@acme.example"]);
    write(&other, "theirs.py", "theirs\n");
    commit(&other, "Theirs");
    run(&other, &["push", "--quiet", "origin", "main"]);

    let main = named("main");
    Git.fetch(&root, "origin").await.unwrap();
    assert!(!root.join("theirs.py").exists());
    let source = Source::remote("origin", &main);
    let done = Git.merge_source(&root, &source, &main).await.unwrap();
    let MergeTry::Done(tip) = done else {
        panic!("{done:?}")
    };
    assert!(root.join("theirs.py").exists());
    assert_eq!(run(&other, &["rev-parse", "HEAD"]), tip);
    // The remote has it, so it is not Lodestone's to take back.
    assert_eq!(Git.undoable_merge(&root, &main).await.unwrap(), None);
    let undo = Git.undo_merge(&root, &main, &tip).await;
    assert!(matches!(undo, Err(GitError::Refused(_))), "{undo:?}");
}

// Ways to lose work that a review found.

fn small() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let root = dir.path().join("p");
    std::fs::create_dir(&root).expect("the test can be set up");
    run(&root, &["init", "--quiet", "--initial-branch=main"]);
    run(&root, &["config", "user.name", "A"]);
    run(&root, &["config", "user.email", "a@b.example"]);
    write(&root, "a.txt", "a\n");
    write(&root, "conf.txt", "one\ntwo\nthree\n");
    commit(&root, "First");
    (dir, root)
}

async fn task_changes(dir: &Path, root: &Path, id: &str, file: &str, text: &str) -> Worktree {
    let base = Git
        .begin_in_folder(root, "main")
        .await
        .expect("the test can be set up");
    let tree = Git
        .add_worktree(root, &dir.join(id), &base)
        .await
        .expect("the test can be set up");
    write(&tree.path, file, text);
    Git.collect(&tree).await.expect("the test can be set up");
    Git.commit(&tree, "task")
        .await
        .expect("the test can be set up");
    tree
}

/// Lands the work, also when the folder moved on meanwhile.
async fn land(root: &Path, mut tree: Worktree) -> String {
    loop {
        match Git
            .land(root, &tree, "main", "t1")
            .await
            .expect("the test can be set up")
        {
            Merged::Moved(moved) => tree = moved,
            Merged::Done(commit) => return commit,
            other => unreachable!("{other:?}"),
        }
    }
}

const FOUR: &str = "one\ntwo\nthree\nfour\n";

#[tokio::test]
async fn landing_keeps_edits_in_files_that_git_does_not_look_at() {
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        let (dir, root) = small();
        run(&root, &["update-index", flag, "conf.txt"]);
        write(&root, "conf.txt", "my own setting\n");
        let tree = task_changes(dir.path(), &root, "t1", "conf.txt", FOUR).await;
        assert!(Git.land(&root, &tree, "main", "t1").await.is_err());
        let now = std::fs::read_to_string(root.join("conf.txt")).unwrap();
        assert_eq!(now, "my own setting\n");
    }
}

#[tokio::test]
async fn taking_out_a_change_that_the_user_made_too_keeps_the_rest() {
    let (dir, root) = small();
    let tree = task_changes(dir.path(), &root, "t1", "conf.txt", FOUR).await;
    write(&root, "conf.txt", FOUR);
    write(&root, "a.txt", "a\nhours of work\n");
    write(&root, "mine.txt", "new\n");
    let commit = land(&root, tree).await;
    let out = Git.take_out_of_folder(&root, "main", "t1", &commit).await;
    let a = std::fs::read_to_string(root.join("a.txt")).unwrap();
    assert!(
        a.contains("hours") && root.join("mine.txt").exists(),
        "{out:?}"
    );

    // The same when the user committed it: that commit is not the task's.
    let (dir, root) = small();
    let tree = task_changes(dir.path(), &root, "t1", "conf.txt", FOUR).await;
    write(&root, "conf.txt", FOUR);
    self::commit(&root, "mine");
    assert_ne!(land(&root, tree).await, run(&root, &["rev-parse", "HEAD"]));
}

#[tokio::test]
async fn a_killed_landing_does_not_go_to_another_branch() {
    let (dir, root) = small();
    let tree = task_changes(dir.path(), &root, "t1", "conf.txt", FOUR).await;
    let commit = run(&tree.path, &["rev-parse", "HEAD"]);
    run(&root, &["update-ref", "refs/lodestone/landing/t1", &commit]);
    run(&root, &["switch", "-q", "-c", "other"]);
    let r = Git.has_landed(&root, "main", "t1", &commit).await;
    assert_eq!(run(&root, &["status", "--porcelain"]), "", "{r:?}");
}

#[tokio::test]
async fn an_undo_keeps_an_ignored_file_where_a_folder_comes_back() {
    let (_dir, root) = small();
    std::fs::create_dir(root.join("x")).unwrap();
    write(&root, "x/y", "y\n");
    write(&root, ".gitignore", "/x\n");
    run(&root, &["add", "-f", "x/y", ".gitignore"]);
    run(&root, &["commit", "-qm", "x"]);
    run(&root, &["switch", "-q", "-c", "feat"]);
    run(&root, &["rm", "-q", "x/y"]);
    run(&root, &["commit", "-qm", "gone"]);
    run(&root, &["switch", "-q", "main"]);
    let Ok(MergeTry::Done(m)) = Git
        .merge_source(&root, &Source::branch(&named("feat")), &named("main"))
        .await
    else {
        panic!()
    };
    assert!(!root.join("x").exists());
    write(&root, "x", "my ignored file\n");
    let u = Git.undo_merge(&root, &named("main"), &m).await;
    assert_eq!(
        std::fs::read_to_string(root.join("x")).ok().as_deref(),
        Some("my ignored file\n"),
        "{u:?}"
    );
}

#[tokio::test]
async fn a_conflict_in_a_name_that_is_no_text_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let (_dir, root) = small();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    let put = |t: &str| std::fs::write(root.join(name), t).unwrap();
    put("1\n");
    commit(&root, "n");
    run(&root, &["switch", "-q", "-c", "feat"]);
    put("2\n");
    commit(&root, "f");
    run(&root, &["switch", "-q", "main"]);
    put("3\n");
    commit(&root, "m");
    let source = Source::branch(&named("feat"));
    assert!(Git
        .merge_source(&root, &source, &named("main"))
        .await
        .is_err());
    assert_eq!(std::fs::read(root.join(name)).unwrap(), b"3\n");
}

#[tokio::test]
async fn a_prepared_merge_reaches_its_branch_only_when_it_lands() {
    let (_dir, root) = small();
    run(&root, &["switch", "--quiet", "--create", "fix/rounding"]);
    write(&root, "round.py", "round\n");
    commit(&root, "Round");
    run(&root, &["switch", "--quiet", "main"]);
    std::fs::create_dir(root.join("migrations")).unwrap();
    write(&root, "migrations/2.sql", "one\ntwo\n");
    commit(&root, "A migration");
    let (source, base) = (Source::branch(&named("main")), named("fix/rounding"));
    let ours = run(&root, &["rev-parse", "fix/rounding"]);

    let Ok(Prepared::Ready(merge)) = Git.prepare_merge(&root, &source, &base).await else {
        panic!("nothing is in the way");
    };
    assert_eq!(merge.ours, ours);
    assert_eq!(run(&root, &["rev-parse", "fix/rounding"]), ours);
    let files = Git
        .brought_files(&root, &ours, &merge.commit)
        .await
        .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!((files[0].sort, files[0].added), (FileSort::Migration, 2));

    for _ in 0..2 {
        // The second time, such as after a crash, changes nothing.
        let landed = Git.land_merge(&root, &base, &ours, &merge.commit).await;
        landed.expect("it lands");
        assert_eq!(run(&root, &["rev-parse", "fix/rounding"]), merge.commit);
    }
    let again = Git.prepare_merge(&root, &source, &base).await.unwrap();
    assert_eq!(again, Prepared::Nothing);
    assert_eq!(run(&root, &["for-each-ref", "refs/lodestone/prepared"]), "");
}

#[tokio::test]
async fn a_prepared_merge_does_not_land_on_newer_commits() {
    let (_dir, root) = small();
    run(&root, &["branch", "fix/rounding"]);
    write(&root, "new.py", "new\n");
    commit(&root, "New");
    let (source, base) = (Source::branch(&named("main")), named("fix/rounding"));
    let Ok(Prepared::Ready(merge)) = Git.prepare_merge(&root, &source, &base).await else {
        panic!("nothing is in the way");
    };
    run(&root, &["switch", "--quiet", "fix/rounding"]);
    write(&root, "other.py", "other\n");
    commit(&root, "Other");
    let landed = Git
        .land_merge(&root, &base, &merge.ours, &merge.commit)
        .await;
    assert!(
        matches!(landed, Err(GitError::MovedOn { .. })),
        "{landed:?}"
    );
}
