//! What the user does with branches from the window, on real repositories in temporary folders.

use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_git::{Git, GitError, PlanBranch, Standing, Vcs};

fn run(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn named(name: &str) -> PlanBranch {
    PlanBranch::new(name).expect("a name")
}

/// A repository with `main` checked out, and the branch `feat/rates` with one more file.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let root = dir.path().join("billing-api");
    std::fs::create_dir(&root).expect("the test can be set up");
    run(&root, &["init", "--quiet", "--initial-branch=main"]);
    run(&root, &["config", "user.name", "Acme Developer"]);
    run(&root, &["config", "user.email", "dev@acme.example"]);
    commit(&root, "invoice.py", "total = 1\n");
    run(&root, &["switch", "--quiet", "-c", "feat/rates"]);
    commit(&root, "rates.py", "RATE = 2\n");
    run(&root, &["switch", "--quiet", "main"]);
    (dir, root)
}

fn commit(root: &Path, file: &str, text: &str) {
    std::fs::write(root.join(file), text).expect("the test can be set up");
    run(root, &["add", "."]);
    run(
        root,
        &["commit", "--quiet", "-m", &format!("Change {file}")],
    );
}

#[tokio::test]
async fn a_merge_moves_the_branch_and_the_files_together() {
    let (_dir, root) = project();
    let (rates, main) = (named("feat/rates"), named("main"));
    let standing = Git.standing(&root, &rates, &main).await.unwrap();
    assert_eq!(
        standing,
        Standing {
            ahead: 1,
            behind: 0
        }
    );
    assert_eq!(
        Git.subjects(&root, &rates, &main).await.unwrap(),
        ["Change rates.py"]
    );
    // Both moved on, so a commit joins them.
    commit(&root, "invoice.py", "total = 3\n");
    std::fs::write(root.join("notes.txt"), "mine\n").unwrap();
    let new = Git.merge_into(&root, &rates, &main).await.unwrap();
    assert_eq!(run(&root, &["rev-parse", "main"]), new);
    assert_eq!(
        run(&root, &["log", "-1", "--format=%s"]),
        "Merge branch 'feat/rates'"
    );
    assert!(root.join("rates.py").exists());
    assert_eq!(run(&root, &["status", "--porcelain"]), "?? notes.txt");
    // Again, there is nothing to do.
    assert_eq!(Git.merge_into(&root, &rates, &main).await.unwrap(), new);
}

#[tokio::test]
async fn a_merge_into_a_branch_that_is_not_checked_out_leaves_the_folder_alone() {
    let (_dir, root) = project();
    run(&root, &["branch", "develop"]);
    std::fs::write(root.join("invoice.py"), "not saved\n").unwrap();
    Git.merge_into(&root, &named("feat/rates"), &named("develop"))
        .await
        .unwrap();
    assert_eq!(run(&root, &["show", "develop:rates.py"]), "RATE = 2");
    assert!(!root.join("rates.py").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("invoice.py")).unwrap(),
        "not saved\n"
    );
}

#[tokio::test]
async fn what_does_not_fit_changes_nothing() {
    let (_dir, root) = project();
    let (rates, main) = (named("feat/rates"), named("main"));
    let refused = async |part: &str| {
        let before = [
            run(&root, &["show-ref"]),
            run(&root, &["status", "--porcelain"]),
            run(&root, &["diff"]),
        ];
        let e = Git.merge_into(&root, &rates, &main).await.unwrap_err();
        assert!(
            matches!(&e, GitError::Refused(why) if why.contains(part)),
            "{e}"
        );
        let after = [
            run(&root, &["show-ref"]),
            run(&root, &["status", "--porcelain"]),
            run(&root, &["diff"]),
        ];
        assert_eq!(after, before);
    };
    std::fs::write(root.join("invoice.py"), "not saved\n").unwrap();
    refused("not committed").await;
    run(&root, &["checkout", "--quiet", "invoice.py"]);
    // A new file of the user with the same name.
    std::fs::write(root.join("rates.py"), "mine\n").unwrap();
    refused("rates.py").await;
    assert_eq!(
        std::fs::read_to_string(root.join("rates.py")).unwrap(),
        "mine\n"
    );
    commit(&root, "rates.py", "RATE = 5\n");
    refused("the same lines of rates.py").await;
}

#[tokio::test]
async fn a_branch_is_made_and_deleted_without_a_loss() {
    let (_dir, root) = project();
    let (new, main) = (named("fix/BIL-3"), named("main"));
    let tip = Git.make_branch(&root, &new, &main).await.unwrap();
    assert_eq!(tip, run(&root, &["rev-parse", "main"]));
    assert!(Git.make_branch(&root, &new, &main).await.is_err());
    assert!(Git
        .make_branch(&root, &named("x"), &named("nowhere"))
        .await
        .is_err());
    Git.unmake_branch(&root, &new, &tip).await.unwrap();
    let names = Git.branches(&root).await.unwrap();
    let names: Vec<_> = names
        .iter()
        .map(|b| (b.name.as_str(), b.is_current))
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.contains(&("main", true)) && names.contains(&("feat/rates", false)));

    let rates = named("feat/rates");
    let tip = run(&root, &["rev-parse", "feat/rates"]);
    Git.delete_branch(&root, &rates).await.unwrap();
    assert_eq!(run(&root, &["branch", "--list", "feat/rates"]), "");
    let kept = format!("refs/lodestone/left/branches/feat/rates/{tip}");
    assert_eq!(run(&root, &["rev-parse", &kept]), tip);
    assert!(matches!(
        Git.delete_branch(&root, &main).await,
        Err(GitError::CheckedOut { .. })
    ));
}

#[tokio::test]
async fn a_push_is_never_forced() {
    let (dir, root) = project();
    let bare = dir.path().join("shared.git");
    run(dir.path(), &["init", "--quiet", "--bare", "shared.git"]);
    assert_eq!(Git.remote(&root).await.unwrap(), None);
    let address = bare.display().to_string();
    run(&root, &["remote", "add", "origin", &address]);
    assert_eq!(
        Git.remote(&root).await.unwrap(),
        Some(("origin".into(), address))
    );
    let rates = named("feat/rates");
    Git.push(&root, "origin", &rates).await.unwrap();
    let there = run(&bare, &["rev-parse", "feat/rates"]);
    assert_eq!(there, run(&root, &["rev-parse", "feat/rates"]));
    // Somebody else has pushed something that is not here.
    run(&root, &["switch", "--quiet", "feat/rates"]);
    run(
        &root,
        &["commit", "--quiet", "--amend", "-m", "Other words"],
    );
    assert!(Git.push(&root, "origin", &rates).await.is_err());
    assert_eq!(run(&bare, &["rev-parse", "feat/rates"]), there);
}

#[tokio::test]
async fn a_branch_without_commits_of_its_own_sees_what_was_merged() {
    let (_dir, root) = project();
    let (work, main) = (named("feat/later"), named("main"));
    let before = Git.open_branch(&root, &work).await.unwrap();
    Git.merge_into(&root, &named("feat/rates"), &main)
        .await
        .unwrap();
    let merged = run(&root, &["rev-parse", "main"]);
    assert_ne!(before, merged);
    assert_eq!(
        Git.catch_up(&root, &work, Some(&main)).await.unwrap(),
        merged
    );
    assert_eq!(run(&root, &["rev-parse", "feat/later"]), merged);
    // One with work that is nowhere else is never moved.
    run(&root, &["switch", "--quiet", "feat/later"]);
    commit(&root, "later.py", "x = 1\n");
    let own = run(&root, &["rev-parse", "HEAD"]);
    run(&root, &["switch", "--quiet", "main"]);
    commit(&root, "invoice.py", "total = 3\n");
    assert_eq!(Git.catch_up(&root, &work, Some(&main)).await.unwrap(), own);
    assert_eq!(run(&root, &["rev-parse", "feat/later"]), own);
}
