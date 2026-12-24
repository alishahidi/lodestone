//! Finished work that comes into the user's own folder, on real repositories in temporary folders. What counts: nothing of the
//! user is lost, whatever happens in between.
#![cfg(unix)]

use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_git::{Git, GitError, InFolder, Merged, Vcs, Worktree};

const BRANCH: &str = "feat/name";

fn run(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_owned()
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().expect("the test can be set up"))
        .expect("the test can be set up");
    std::fs::write(path, text).expect("the test can be set up");
}

fn read(root: &Path, file: &str) -> String {
    std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| format!("({e})"))
}

/// A repository on `feat/name` with work of the user in it: one file staged, one changed, one new and one ignored.
struct Setup {
    _dir: tempfile::TempDir,
    root: PathBuf,
    trees: PathBuf,
}

impl Setup {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let root = dir.path().join("web");
        std::fs::create_dir(&root).expect("the test can be set up");
        run(&root, &["init", "--quiet", "--initial-branch=main"]);
        run(&root, &["config", "user.name", "Acme Developer"]);
        run(&root, &["config", "user.email", "dev@acme.example"]);
        write(&root, "a.txt", "1\n2\n3\n4\n5\n6\n7\n8\n");
        write(&root, "staged.txt", "one\n");
        write(&root, "old/gone.txt", "old\n");
        write(&root, ".gitignore", ".env\n");
        run(&root, &["add", "."]);
        run(&root, &["commit", "--quiet", "-m", "Begin"]);
        run(&root, &["switch", "--quiet", "-c", BRANCH]);
        write(&root, "staged.txt", "staged by hand\n");
        run(&root, &["add", "staged.txt"]);
        write(&root, "a.txt", "mine\n2\n3\n4\n5\n6\n7\n8\n");
        write(&root, "note.txt", "my note\n");
        write(&root, ".env", "KEY=mine\n");
        let trees = dir.path().join("trees");
        Self {
            _dir: dir,
            root,
            trees,
        }
    }

    async fn begin(&self, task: &str) -> Worktree {
        let start = Git
            .begin_in_folder(&self.root, BRANCH)
            .await
            .expect("the test can be set up");
        let place = self.trees.join(task);
        let tree = Git.add_worktree(&self.root, &place, &start);
        tree.await.expect("the test can be set up")
    }

    async fn end(&self, tree: &Worktree, task: &str) -> Result<Merged, GitError> {
        Git.collect(tree).await.expect("the test can be set up");
        Git.commit(tree, "Work")
            .await
            .expect("the test can be set up");
        Git.land(&self.root, tree, BRANCH, task).await
    }

    fn status(&self) -> String {
        run(&self.root, &["status", "--porcelain", "-uall"])
    }

    /// Nothing that was made ready stays behind.
    fn is_tidy(&self) -> bool {
        let left = std::fs::read_dir(self.root.join(".git"))
            .expect("the test can be set up")
            .flatten();
        let names: Vec<_> = left
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        !names
            .iter()
            .any(|n| n.starts_with("lodestone-landing") || n.contains("index.look"))
    }
}

fn done(merged: Result<Merged, GitError>) -> String {
    match merged.expect("the test can be set up") {
        Merged::Done(commit) => commit,
        other => panic!("it did not land: {other:?}"),
    }
}

#[tokio::test]
async fn work_starts_from_the_folder_and_lands_in_it_without_a_commit() {
    let s = Setup::new();
    let head = run(&s.root, &["rev-parse", "HEAD"]);
    let index = std::fs::read(s.root.join(".git/index")).unwrap();
    let tree = s.begin("t1").await;
    // It sees what is not committed, but nothing that is ignored.
    assert_eq!(read(&tree.path, "note.txt"), "my note\n");
    assert_eq!(read(&tree.path, "staged.txt"), "staged by hand\n");
    assert!(!tree.path.join(".env").exists());
    write(&tree.path, "a.txt", "mine\n2\n3\n4\n5\n6\n7\neight\n");
    write(&tree.path, "src/new.sh", "#!/bin/sh\n");
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(tree.path.join("src/new.sh"), mode).unwrap();
    symlink("new.sh", tree.path.join("src/link")).unwrap();
    std::fs::remove_file(tree.path.join("old/gone.txt")).unwrap();
    let commit = done(s.end(&tree, "t1").await);

    assert_eq!(read(&s.root, "a.txt"), "mine\n2\n3\n4\n5\n6\n7\neight\n");
    let new = s.root.join("src/new.sh").metadata().unwrap();
    assert_eq!(new.permissions().mode() & 0o111, 0o111);
    assert!(s.root.join("src/link").is_symlink());
    assert!(!s.root.join("old").exists());
    assert_eq!(read(&s.root, ".env"), "KEY=mine\n");
    // Nothing is committed, and what was staged is still that and nothing more.
    assert_eq!(run(&s.root, &["rev-parse", "HEAD"]), head);
    assert_eq!(std::fs::read(s.root.join(".git/index")).unwrap(), index);
    assert!(Git
        .has_landed(&s.root, BRANCH, "t1", &commit)
        .await
        .unwrap());
    assert!(s.is_tidy());

    // The next one sees it, and the same state is not kept twice.
    let next = s.begin("t2").await;
    assert_eq!(next.base, commit);
}

#[tokio::test]
async fn two_that_ran_at_the_same_time_are_joined_and_looked_at_again() {
    let s = Setup::new();
    let (one, two) = (s.begin("t1").await, s.begin("t2").await);
    write(&one.path, "a.txt", "mine\n2\n3\n4\n5\n6\n7\neight\n");
    write(&two.path, "a.txt", "mine\n2\n3\nfour\n5\n6\n7\n8\n");
    done(s.end(&one, "t1").await);
    // The user goes on writing too.
    write(&s.root, "note.txt", "my longer note\n");
    let before = s.status();
    let moved = match s.end(&two, "t2").await.unwrap() {
        Merged::Moved(moved) => moved,
        other => panic!("it was not checked again: {other:?}"),
    };
    assert_eq!(s.status(), before);
    assert_eq!(read(&moved.path, "note.txt"), "my longer note\n");
    done(s.end(&moved, "t2").await);
    assert_eq!(read(&s.root, "a.txt"), "mine\n2\n3\nfour\n5\n6\n7\neight\n");
    assert_eq!(read(&s.root, "note.txt"), "my longer note\n");
}

#[tokio::test]
async fn nothing_is_written_when_it_does_not_fit() {
    let s = Setup::new();
    let tree = s.begin("t1").await;
    write(&tree.path, "a.txt", "theirs\n2\n3\n4\n5\n6\n7\n8\n");
    write(&tree.path, "other.txt", "new\n");
    write(&s.root, "a.txt", "mine again\n2\n3\n4\n5\n6\n7\n8\n");
    let ended = s.end(&tree, "t1").await.unwrap();
    assert_eq!(ended, Merged::Conflict(vec!["a.txt".into()]));
    assert_eq!(read(&s.root, "a.txt"), "mine again\n2\n3\n4\n5\n6\n7\n8\n");
    assert!(!s.root.join("other.txt").exists());

    // An ignored file of the user is not written over either.
    let tree = s.begin("t2").await;
    write(&tree.path, ".gitignore", "");
    write(&tree.path, "one.txt", "new\n");
    write(&tree.path, ".env", "KEY=theirs\n");
    assert!(s.end(&tree, "t2").await.is_err());
    assert_eq!(read(&s.root, ".env"), "KEY=mine\n");
    assert_eq!(read(&s.root, ".gitignore"), ".env\n");
    assert!(!s.root.join("one.txt").exists());

    // A link that leads out of the project is not followed.
    let outside = s.trees.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let tree = s.begin("t3").await;
    write(&tree.path, "lib/x.txt", "new\n");
    write(&tree.path, "aa.txt", "new\n");
    std::fs::write(s.root.join(".git/info/exclude"), "lib\n").unwrap();
    symlink(&outside, s.root.join("lib")).unwrap();
    run(&s.root, &["status"]);
    assert!(Git.collect(&tree).await.is_ok());
    let args = ["add", "--force", "lib/x.txt"];
    run(&tree.path, &args);
    run(&tree.path, &["commit", "--quiet", "-m", "x"]);
    assert!(Git.land(&s.root, &tree, BRANCH, "t3").await.is_err());
    assert!(!outside.join("x.txt").exists());
    // What was written before it stopped is gone again.
    assert!(!s.root.join("aa.txt").exists());
    assert!(s.is_tidy());
}

#[tokio::test]
async fn it_waits_while_the_folder_is_somewhere_else() {
    let s = Setup::new();
    let tree = s.begin("t1").await;
    write(&tree.path, "new.txt", "new\n");
    run(&s.root, &["switch", "--quiet", "-c", "other"]);
    let e = s.end(&tree, "t1").await.unwrap_err();
    assert!(matches!(e, GitError::FolderWaits(_)), "{e}");
    assert!(e.to_string().contains("other is checked out"), "{e}");
    assert!(!s.root.join("new.txt").exists());
    run(&s.root, &["switch", "--quiet", BRANCH]);
    done(Git.land(&s.root, &tree, BRANCH, "t1").await);
    assert!(s.root.join("new.txt").exists());
}

#[tokio::test]
async fn it_can_be_taken_out_and_put_back_and_the_users_edits_stay() {
    let s = Setup::new();
    let before = s.status();
    let tree = s.begin("t1").await;
    write(&tree.path, "a.txt", "mine\n2\n3\n4\n5\n6\n7\neight\n");
    write(&tree.path, "src/new.txt", "new\n");
    std::fs::remove_file(tree.path.join("old/gone.txt")).unwrap();
    let commit = done(s.end(&tree, "t1").await);
    // The user edits the same file at another place.
    write(&s.root, "a.txt", "mine\ntwo\n3\n4\n5\n6\n7\neight\n");
    let out = || Git.take_out_of_folder(&s.root, BRANCH, "t1", &commit);
    out().await.unwrap();
    assert_eq!(read(&s.root, "a.txt"), "mine\ntwo\n3\n4\n5\n6\n7\n8\n");
    assert_eq!(s.status(), before);
    assert_eq!(read(&s.root, "old/gone.txt"), "old\n");
    assert!(!Git
        .has_landed(&s.root, BRANCH, "t1", &commit)
        .await
        .unwrap());
    let back = Git.put_back_in_folder(&s.root, BRANCH, "t1", &commit);
    back.await.unwrap();
    assert_eq!(read(&s.root, "a.txt"), "mine\ntwo\n3\n4\n5\n6\n7\neight\n");
    assert_eq!(read(&s.root, "src/new.txt"), "new\n");
    // Not when the user went on in the same lines.
    write(
        &s.root,
        "a.txt",
        "mine\ntwo\n3\n4\n5\n6\n7\neight and more\n",
    );
    assert!(out().await.is_err());
    assert_eq!(
        read(&s.root, "a.txt"),
        "mine\ntwo\n3\n4\n5\n6\n7\neight and more\n"
    );
    assert_eq!(read(&s.root, "src/new.txt"), "new\n");
}

#[tokio::test]
async fn an_interrupted_landing_is_finished_and_never_over_a_new_edit() {
    let s = Setup::new();
    let tree = s.begin("t1").await;
    write(&tree.path, "a.txt", "mine\n2\n3\n4\n5\n6\n7\neight\n");
    write(&tree.path, "new.txt", "new\n");
    Git.collect(&tree).await.unwrap();
    let commit = Git.commit(&tree, "Work").await.unwrap();
    // Killed after the first of two files.
    run(
        &s.root,
        &["update-ref", "refs/lodestone/landing/t1", &commit],
    );
    write(&s.root, "a.txt", "mine\n2\n3\n4\n5\n6\n7\neight\n");
    let copy = std::fs::read(s.root.join("a.txt")).unwrap();
    assert!(Git
        .has_landed(&s.root, BRANCH, "t1", &commit)
        .await
        .unwrap());
    assert_eq!(read(&s.root, "new.txt"), "new\n");
    assert_eq!(std::fs::read(s.root.join("a.txt")).unwrap(), copy);

    run(&s.root, &["update-ref", "-d", "refs/lodestone/landed/t1"]);
    run(
        &s.root,
        &["update-ref", "refs/lodestone/landing/t1", &commit],
    );
    write(&s.root, "a.txt", "something else\n");
    let e = Git
        .has_landed(&s.root, BRANCH, "t1", &commit)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("a.txt"), "{e}");
    assert_eq!(read(&s.root, "a.txt"), "something else\n");
}

#[tokio::test]
async fn a_file_and_a_folder_can_change_places() {
    let s = Setup::new();
    let tree = s.begin("t1").await;
    std::fs::remove_dir_all(tree.path.join("old")).unwrap();
    write(&tree.path, "old", "a file now\n");
    std::fs::remove_file(tree.path.join("note.txt")).unwrap();
    write(&tree.path, "note.txt/inner.txt", "a folder now\n");
    let commit = done(s.end(&tree, "t1").await);
    assert_eq!(read(&s.root, "old"), "a file now\n");
    assert_eq!(read(&s.root, "note.txt/inner.txt"), "a folder now\n");
    let out = Git.take_out_of_folder(&s.root, BRANCH, "t1", &commit);
    out.await.unwrap();
    assert_eq!(read(&s.root, "old/gone.txt"), "old\n");
    assert_eq!(read(&s.root, "note.txt"), "my note\n");
}

#[tokio::test]
async fn it_is_known_which_work_is_in_the_folder_and_not_committed() {
    let s = Setup::new();
    let mut commits = Vec::new();
    for (task, file) in [("t1", "one.txt"), ("t2", "two.txt"), ("t3", "three.txt")] {
        let tree = s.begin(task).await;
        write(&tree.path, file, "from a task\n");
        Git.collect(&tree).await.expect("it is seen");
        Git.commit(&tree, task).await.expect("it is committed");
        let landed = Git.land(&s.root, &tree, BRANCH, task).await;
        let Ok(Merged::Done(commit)) = landed else {
            panic!("{landed:?}")
        };
        commits.push(commit);
    }
    // The user commits the first one, and goes on in the second.
    run(&s.root, &["add", "one.txt"]);
    run(
        &s.root,
        &["commit", "--quiet", "-m", "One", "--", "one.txt"],
    );
    write(&s.root, "two.txt", "mine\n");
    commits.push("0123456789012345678901234567890123456789".into());
    let before = run(&s.root, &["status", "--porcelain"]);
    let found = Git.not_committed(&s.root, BRANCH, &commits).await;
    use InFolder::{AsItWas, Changed, No};
    assert_eq!(found.unwrap(), [No, Changed, AsItWas, No]);
    assert_eq!(run(&s.root, &["status", "--porcelain"]), before);
}
