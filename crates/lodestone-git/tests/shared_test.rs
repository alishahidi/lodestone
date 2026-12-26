//! What the shared branches of a project say, on real repositories in temporary folders.

use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_git::{Git, SharedFile};

fn run(folder: &Path, args: &[&str]) {
    let output = Command::new("git").args(args).current_dir(folder).output();
    let output = output.expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

fn commit(root: &Path, files: &[(&str, &str)]) {
    for (file, text) in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the test can be set up");
        std::fs::write(path, text).expect("the test can be set up");
    }
    run(root, &["add", "."]);
    run(root, &["commit", "--quiet", "-m", "Change files"]);
}

/// A repository with `main` checked out.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let root = dir.path().join("billing-api");
    std::fs::create_dir(&root).expect("the test can be set up");
    run(&root, &["init", "--quiet", "--initial-branch=main"]);
    run(&root, &["config", "user.name", "Acme Developer"]);
    run(&root, &["config", "user.email", "dev@acme.example"]);
    commit(&root, &[("pom.xml", "one"), ("a/pom.xml", "same")]);
    (dir, root)
}

async fn read(root: &Path) -> Vec<(String, String, String)> {
    let files = Git.files_of_shared_branches(root, |path| path.ends_with("pom.xml"));
    let short = |f: SharedFile| (f.branch, f.path, f.text);
    files
        .await
        .expect("the branches can be read")
        .into_iter()
        .map(short)
        .collect()
}

#[tokio::test]
async fn a_shared_branch_is_read_and_one_of_a_person_is_not() {
    let (_dir, root) = project();
    run(&root, &["switch", "--quiet", "-c", "develop"]);
    commit(
        &root,
        &[
            ("pom.xml", "two\nlines é\n"),
            ("b.txt", "x"),
            ("c/pom.xml", ""),
        ],
    );
    run(&root, &["switch", "--quiet", "-c", "feat/rates"]);
    commit(&root, &[("pom.xml", "three")]);
    run(&root, &["switch", "--quiet", "main"]);
    let expected = [
        ("develop", "a/pom.xml", "same"),
        ("develop", "c/pom.xml", ""),
        ("develop", "pom.xml", "two\nlines é\n"),
    ];
    let expected = expected.map(|(a, b, c)| (a.into(), b.into(), c.into()));
    assert_eq!(read(&root).await, expected);
    // The folder is as it was.
    let text = std::fs::read_to_string(root.join("pom.xml")).unwrap();
    assert_eq!(text, "one");

    // What is in the folder already is no news.
    run(&root, &["merge", "--quiet", "develop"]);
    assert_eq!(read(&root).await, []);
}

#[tokio::test]
async fn a_branch_of_the_remote_is_read_too() {
    let (dir, root) = project();
    run(dir.path(), &["clone", "--quiet", "billing-api", "copy"]);
    run(&root, &["switch", "--quiet", "-c", "staging"]);
    commit(&root, &[("pom.xml", "two")]);
    let copy = dir.path().join("copy");
    run(&copy, &["fetch", "--quiet"]);
    let found = read(&copy).await;
    let expected = ("origin/staging".into(), "pom.xml".into(), "two".into());
    assert!(found.contains(&expected), "{found:?}");
}

#[tokio::test]
async fn a_folder_without_a_repository_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Git
        .files_of_shared_branches(dir.path(), |_| true)
        .await
        .is_err());
}
