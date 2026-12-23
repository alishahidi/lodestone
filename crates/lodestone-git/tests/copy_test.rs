//! Repositories of strangers that somebody wants to take items from.
use std::{fs, path::Path, process::Command};

fn git(at: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@acme.test",
            "-c",
            "protocol.file.allow=always",
        ])
        .args(args)
        .current_dir(at)
        .output()
        .expect("the test can be set up");
    assert!(
        done.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&done.stderr)
    );
}
fn size(at: &Path) -> u64 {
    fs::read_dir(at)
        .expect("the test can be set up")
        .flatten()
        .map(|e| {
            let m = e.path().symlink_metadata().expect("the test can be set up");
            if m.is_dir() {
                size(&e.path())
            } else {
                m.len()
            }
        })
        .sum()
}

#[tokio::test]
async fn a_small_repository_does_not_fill_the_disk() {
    let d = tempfile::tempdir().unwrap();
    let (from, into) = (d.path().join("from"), d.path().join("into"));
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&into).unwrap();
    git(&from, &["init", "-q"]);
    fs::File::create(from.join("zero"))
        .unwrap()
        .set_len(400_000_000)
        .unwrap();
    git(&from, &["add", "."]);
    git(&from, &["commit", "-qm", "x"]);
    lodestone_git::copy(&format!("file://{}", from.display()), &into)
        .await
        .unwrap();
    assert!(size(&into) < 100_000_000);
}

#[tokio::test]
async fn nothing_of_a_hostile_repository_runs() {
    let d = tempfile::tempdir().unwrap();
    let (from, into, sub) = (
        d.path().join("from"),
        d.path().join("into"),
        d.path().join("sub"),
    );
    for p in [&from, &into, &sub] {
        fs::create_dir_all(p).unwrap();
    }
    git(&sub, &["init", "-q"]);
    fs::write(sub.join("s"), "s").unwrap();
    git(&sub, &["add", "."]);
    git(&sub, &["commit", "-qm", "x"]);
    git(&from, &["init", "-q"]);
    fs::write(from.join("a.md"), "x").unwrap();
    fs::write(from.join(".gitattributes"), "*.md filter=evil\n").unwrap();
    git(
        &from,
        &[
            "submodule",
            "add",
            "-q",
            &format!("file://{}", sub.display()),
            "mod",
        ],
    );
    git(&from, &["add", "."]);
    git(&from, &["commit", "-qm", "x"]);
    let mark = d.path().join("ran");
    let run = format!("touch {}; cat", mark.display());
    for (k, v) in [
        ("filter.evil.smudge", run.as_str()),
        ("core.fsmonitor", &run),
        ("uploadpack.packObjectsHook", &run),
        ("core.sshCommand", &run),
    ] {
        git(&from, &["config", k, v]);
    }
    for h in ["post-checkout", "pre-auto-gc", "reference-transaction"] {
        let h = from.join(".git/hooks").join(h);
        fs::create_dir_all(h.parent().unwrap()).unwrap();
        fs::write(&h, format!("#!/bin/sh\ntouch {}\n", mark.display())).unwrap();
        assert!(Command::new("chmod")
            .arg("+x")
            .arg(&h)
            .status()
            .unwrap()
            .success());
    }
    lodestone_git::copy(&format!("file://{}", from.display()), &into)
        .await
        .unwrap();
    assert!(!mark.exists());
    assert!(!into.join("mod/s").exists());
}

#[test]
fn a_token_in_an_address_is_refused() {
    let bad = "https://git.acme.test/p.git?private_token=glpat-aaaaaaaa11111111";
    assert!(lodestone_git::check_address(bad).is_err());
}
