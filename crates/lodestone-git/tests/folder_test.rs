//! The user's own folder: what a look sees, and what a click commits, on real repositories in temporary folders.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_git::{Folder, Git, Part, PlanBranch};

fn run(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_owned()
}

fn write(root: &Path, file: &str, text: &str) {
    std::fs::write(root.join(file), text).expect("the test can be set up");
}

fn status(root: &Path) -> String {
    run(root, &["status", "--porcelain"])
}

fn owned(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| (*p).to_owned()).collect()
}

/// A repository on `feat/name`, with something staged by the user, a change, a new file and one that is gone.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let root = dir.path().join("web");
    std::fs::create_dir(&root).expect("the test can be set up");
    run(&root, &["init", "--quiet", "--initial-branch=main"]);
    run(&root, &["config", "user.name", "Acme Developer"]);
    run(&root, &["config", "user.email", "dev@acme.example"]);
    for file in ["a.txt", "mine.txt", "old.txt"] {
        write(&root, file, "one\n");
    }
    run(&root, &["add", "."]);
    run(&root, &["commit", "--quiet", "-m", "Begin"]);
    run(&root, &["switch", "--quiet", "-c", "feat/name"]);
    write(&root, "mine.txt", "staged by hand\n");
    run(&root, &["add", "mine.txt"]);
    write(&root, "a.txt", "two\n");
    write(&root, "new [1].txt", "new\n");
    run(&root, &["rm", "--quiet", "old.txt"]);
    (dir, root)
}

#[tokio::test]
async fn a_change_names_its_file_as_the_list_does_in_any_language() {
    let (_dir, root) = project();
    // Also when the user's own settings want the bytes as numbers.
    run(&root, &["config", "core.quotePath", "true"]);
    write(&root, "فاکتور.txt", "new\n");
    let look = Git.look_at_folder(&root).await.unwrap();
    assert!(look.files.iter().any(|f| f.path == "فاکتور.txt"));
    let named = look.patch.contains("+++ b/فاکتور.txt");
    assert!(named, "{}", look.patch);
}

#[tokio::test]
async fn a_look_changes_nothing_and_a_commit_takes_only_what_was_chosen() {
    let (_dir, root) = project();
    let before = status(&root);
    let index = std::fs::read(root.join(".git/index")).unwrap();
    let folder = Git.folder(&root).await.unwrap();
    let expected = Folder {
        branch: Some("feat/name".into()),
        changed: 4,
        middle: None,
    };
    assert_eq!(folder, expected);
    let look = Git.look_at_folder(&root).await.unwrap();
    assert_eq!(look.files.len(), 4);
    assert!(look.patch.contains("+two") && look.patch.contains("+staged by hand"));
    assert_eq!(status(&root), before);
    assert_eq!(std::fs::read(root.join(".git/index")).unwrap(), index);

    let paths = owned(&["a.txt", "new [1].txt", "old.txt"]);
    let commit = Git
        .commit_files(&root, &paths, "#12 Change the name", &look.stamp)
        .await;
    let commit = commit.unwrap();
    assert_eq!(run(&root, &["rev-parse", "feat/name"]), commit);
    let subject = run(&root, &["log", "-1", "--format=%s"]);
    assert_eq!(subject, "#12 Change the name");
    // What the user staged is still staged, and nothing else is left.
    assert_eq!(status(&root), "M  mine.txt");

    // Taken back, every change is in the folder again, and the commit can be found.
    assert_eq!(Git.undoable(&root).await.unwrap(), Some(commit.clone()));
    Git.undo_commit(&root, &commit).await.unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("a.txt")).unwrap(),
        "two\n"
    );
    let again = Git.look_at_folder(&root).await.unwrap();
    assert_eq!(again.stamp, look.stamp);
    let kept = format!("refs/lodestone/left/commits/{commit}");
    assert_eq!(run(&root, &["rev-parse", &kept]), commit);
}

#[tokio::test]
async fn nothing_is_committed_that_was_not_shown() {
    let (_dir, root) = project();
    let look = Git.look_at_folder(&root).await.unwrap();
    let head = run(&root, &["rev-parse", "HEAD"]);
    write(&root, "a.txt", "three\n");
    let commit = |path: &str| {
        let paths = owned(&[path]);
        let (root, stamp) = (root.clone(), look.stamp.clone());
        async move { Git.commit_files(&root, &paths, "x", &stamp).await }
    };
    let e = commit("a.txt").await.unwrap_err().to_string();
    assert!(e.contains("a.txt changed since you looked"), "{e}");
    assert!(commit("nowhere.txt").await.is_err());
    assert_eq!(run(&root, &["rev-parse", "HEAD"]), head);
    // Another file that did not change can still go.
    commit("new [1].txt").await.unwrap();

    // Without a branch, or in the middle of something, nothing is committed.
    run(&root, &["switch", "--quiet", "--detach"]);
    let look = Git.look_at_folder(&root).await.unwrap();
    let paths = owned(&["a.txt"]);
    assert!(Git
        .commit_files(&root, &paths, "x", &look.stamp)
        .await
        .is_err());
    run(&root, &["switch", "--quiet", "feat/name"]);
    write(&root, ".git/MERGE_HEAD", &format!("{head}\n"));
    assert_eq!(Git.folder(&root).await.unwrap().middle, Some("a merge"));
    assert!(Git
        .commit_files(&root, &paths, "x", &look.stamp)
        .await
        .is_err());
}

#[tokio::test]
async fn the_users_own_hook_can_refuse_and_leaves_the_folder_as_it_was() {
    let (_dir, root) = project();
    let hook = root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho the message is not right\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let before = status(&root);
    let look = Git.look_at_folder(&root).await.unwrap();
    let paths = owned(&["a.txt", "new [1].txt"]);
    let e = Git.commit_files(&root, &paths, "x", &look.stamp).await;
    let e = e.unwrap_err().to_string();
    assert!(e.contains("the message is not right"), "{e}");
    assert_eq!(status(&root), before);
}

#[tokio::test]
async fn a_pushed_commit_is_not_taken_back_and_the_remote_says_its_main_branch() {
    let (dir, root) = project();
    let shared = dir.path().join("shared.git");
    run(
        dir.path(),
        &[
            "init",
            "--quiet",
            "--bare",
            "--initial-branch=staging",
            "shared.git",
        ],
    );
    run(
        &root,
        &["remote", "add", "origin", &shared.display().to_string()],
    );
    run(&root, &["push", "--quiet", "origin", "main:staging"]);
    run(&root, &["fetch", "--quiet"]);
    run(&root, &["remote", "set-head", "origin", "--auto"]);
    let main = Git.remote_main(&root, "origin").await.unwrap();
    assert_eq!(main.as_deref(), Some("staging"));
    assert_eq!(
        Git.remote_branches(&root, "origin").await.unwrap(),
        ["staging"]
    );

    let look = Git.look_at_folder(&root).await.unwrap();
    let commit = Git
        .commit_files(&root, &owned(&["a.txt"]), "Two", &look.stamp)
        .await;
    let commit = commit.unwrap();
    let count = Git.count(&root, "HEAD", &["--remotes=origin"]).await;
    assert_eq!(count.unwrap(), 1);
    let own = PlanBranch::new("feat/name").unwrap();
    Git.push(&root, "origin", &own).await.unwrap();
    assert_eq!(run(&shared, &["rev-parse", "feat/name"]), commit);
    assert_eq!(Git.undoable(&root).await.unwrap(), None);
    assert!(Git.undo_commit(&root, &commit).await.is_err());

    // The target that only the remote has is made here when it is needed.
    let staging = PlanBranch::new("staging").unwrap();
    Git.have_branch(&root, "origin", &staging).await.unwrap();
    assert_eq!(
        run(&root, &["rev-parse", "staging"]),
        run(&root, &["rev-parse", "main"])
    );
}

/// Twelve lines, with a change near the top and one near the end.
fn two_parts() -> (tempfile::TempDir, PathBuf, String) {
    let (dir, root) = project();
    let lines = |second: &str, last: &str| {
        let all = (1..=12).map(|n| match n {
            2 => format!("{second}\n"),
            11 => format!("{last}\n"),
            n => format!("line {n}\n"),
        });
        all.collect::<String>()
    };
    write(&root, "long.txt", &lines("line 2", "line 11"));
    run(&root, &["add", "long.txt"]);
    run(
        &root,
        &["commit", "--quiet", "-m", "Long", "--", "long.txt"],
    );
    let now = lines("two\nand more", "eleven");
    write(&root, "long.txt", &now);
    (dir, root, now)
}

const TOP: Part = Part {
    old_from: 2,
    old_lines: 1,
    new_from: 2,
    new_lines: 2,
};

#[tokio::test]
async fn one_part_of_a_file_is_taken_out_and_the_others_stay() {
    let (_dir, root, now) = two_parts();
    let look = Git.look_at_folder(&root).await.unwrap();
    let index = std::fs::read(root.join(".git/index")).unwrap();
    let out = |stamp: String| {
        let root = root.clone();
        async move { Git.take_part_out(&root, "long.txt", TOP, &stamp).await }
    };
    out(look.stamp.clone()).await.expect("it is taken out");
    let read = || std::fs::read_to_string(root.join("long.txt")).unwrap();
    assert_eq!(read(), now.replace("two\nand more", "line 2"));
    assert_eq!(std::fs::read(root.join(".git/index")).unwrap(), index);
    // The numbers belong to the look before, so a second click must not take something else.
    write(&root, "long.txt", &format!("new\n{now}"));
    assert!(out(look.stamp).await.is_err());
    assert_eq!(read(), format!("new\n{now}"));
}

#[tokio::test]
async fn each_part_is_taken_out_at_its_own_place() {
    let (_dir, root) = project();
    let write_all = |lines: &[&str]| write(&root, "same.txt", &(lines.join("\n") + "\n"));
    // Equal lines everywhere, and the parts before change how many lines there are.
    write_all(&["a", "x", "b", "x", "c", "x", "d", "gone", "e"]);
    run(&root, &["add", "same.txt"]);
    run(&root, &["commit", "-qm", "Same", "--", "same.txt"]);
    let now = ["1", "2", "3", "a", "x", "b", "Y", "c", "Y", "new", "d", "e"];
    let part = |old_from, old_lines, new_from, new_lines| Part {
        old_from,
        old_lines,
        new_from,
        new_lines,
    };
    let cases = [
        (
            part(0, 0, 1, 3),
            vec!["a", "x", "b", "Y", "c", "Y", "new", "d", "e"],
        ),
        (
            part(4, 1, 7, 1),
            vec!["1", "2", "3", "a", "x", "b", "x", "c", "Y", "new", "d", "e"],
        ),
        (
            part(6, 1, 9, 2),
            vec!["1", "2", "3", "a", "x", "b", "Y", "c", "x", "d", "e"],
        ),
        (
            part(8, 1, 11, 0),
            vec![
                "1", "2", "3", "a", "x", "b", "Y", "c", "Y", "new", "d", "gone", "e",
            ],
        ),
    ];
    for (part, left) in cases {
        write_all(&now);
        let look = Git.look_at_folder(&root).await.unwrap();
        let out = Git.take_part_out(&root, "same.txt", part, &look.stamp);
        out.await.expect("it is taken out");
        let text = std::fs::read_to_string(root.join("same.txt")).unwrap();
        assert_eq!(text.lines().collect::<Vec<_>>(), left, "{part:?}");
    }
}

#[tokio::test]
async fn a_deleted_file_comes_back_and_a_text_of_before_can_be_read() {
    let (_dir, root) = project();
    let look = Git.look_at_folder(&root).await.unwrap();
    let whole = Part {
        old_from: 1,
        old_lines: 1,
        new_from: 0,
        new_lines: 0,
    };
    let out = Git.take_part_out(&root, "old.txt", whole, &look.stamp);
    out.await.expect("it comes back");
    assert_eq!(
        std::fs::read_to_string(root.join("old.txt")).unwrap(),
        "one\n"
    );
    let name = Git.keep_text(&root, "before\n").await.unwrap();
    let kept = Git.kept_text(&root, &name).await.unwrap();
    assert_eq!(kept.as_deref(), Some("before\n"));
    assert_eq!(Git.kept_text(&root, "HEAD").await.unwrap(), None);
    // Every file that is there, with new ones and without the deleted.
    std::fs::remove_file(root.join("old.txt")).unwrap();
    let all = Git.all_files(&root).await.unwrap();
    assert_eq!(all, ["a.txt", "mine.txt", "new [1].txt"]);
}

#[tokio::test]
async fn the_history_says_how_the_branches_go_together() {
    let (_dir, root) = project();
    run(&root, &["commit", "--quiet", "-am", "Work"]);
    run(&root, &["switch", "--quiet", "main"]);
    run(
        &root,
        &[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Bring it in",
            "feat/name",
        ],
    );
    let all = Git.history(&root, 10).await.unwrap();
    let subjects: Vec<&str> = all.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["Bring it in", "Work", "Begin"]);
    assert_eq!(all[0].branches, ["main"]);
    assert_eq!(all[1].branches, ["feat/name"]);
    assert_eq!(all[0].parents, [all[2].id.clone(), all[1].id.clone()]);
}
