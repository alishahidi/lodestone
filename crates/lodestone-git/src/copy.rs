//! Copies somebody else's repository, only to read its files. The address and the contents can come from
//! a stranger.

use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use crate::command::{failed, git, run, GitError};

/// Enough for the newest files of a repository, also over a slow line.
const LIMIT: Duration = Duration::from_secs(180);

/// Larger files are no texts for a library.
const MAX_FILE: u64 = 1024 * 1024;

/// Most that is written to the disk. A few kilobytes can become any number of gigabytes.
const MAX_ALL: u64 = 200 * 1024 * 1024;

/// What came of copying a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// The commit that was copied.
    pub commit: String,
    /// How many files were left out because they are too large.
    pub too_large: usize,
}

/// Refuses an address that could start a program, sends everything in the open, or holds a password.
pub fn check_address(address: &str) -> Result<(), GitError> {
    let wrong = |why: &'static str| Err(GitError::Address(why));
    if address.starts_with('-') || address.contains(|c: char| c.is_control() || c == ' ') {
        return wrong("That is not a git address.");
    }
    let Some((scheme, rest)) = address.split_once("://") else {
        // `git@host:path`. With `::` git would start a helper.
        let is_short = address.split_once(':').is_some_and(|(host, path)| {
            host.contains('@') && !host.contains('/') && !path.starts_with(':') && !path.is_empty()
        });
        return match is_short {
            true => Ok(()),
            false => {
                wrong("A git address begins with https:// or ssh://, or looks like git@host:path.")
            }
        };
    };
    // A path can hold `@` and `:` too.
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let user = host.rsplit_once('@').map(|(user, _)| user);
    if scheme == "https" && rest.contains(['?', '#']) {
        return wrong("Take everything after ? or # out of the address. It could hold a token.");
    }
    match scheme {
        "https" if user.is_some() => wrong(
            "Take the name and the password out of the address. Git asks your own password store.",
        ),
        "ssh" if user.is_some_and(|u| u.contains(':')) => {
            wrong("Take the password out of the address.")
        }
        "http" => wrong("With http:// anybody on the way could change what you get. Use https://."),
        "https" | "ssh" if host.is_empty() => wrong("That address has no computer in it."),
        "https" | "ssh" | "file" => Ok(()),
        _ => wrong("Use an address that begins with https:// or ssh://."),
    }
}

/// Copies the newest files of the repository at `address` into the empty folder `into`, without those that
/// are too large for a library. Starts no program of the repository, and does not get its submodules or large files.
pub async fn copy(address: &str, into: &Path) -> Result<Copied, GitError> {
    check_address(address)?;
    let args = [
        // Links become small files with the path in them, so that none leads out of the folder.
        "-c",
        "core.symlinks=false",
        "clone",
        "--quiet",
        "--depth=1",
        "--no-tags",
        "--single-branch",
        "--no-recurse-submodules",
        // First the sizes, then the files.
        "--no-checkout",
        // Nothing of the person's own templates, such as hooks.
        "--template=",
        "--",
        address,
        ".",
    ];
    let env = [
        ("GIT_ALLOW_PROTOCOL", OsStr::new("https:ssh:file")),
        ("GIT_LFS_SKIP_SMUDGE", OsStr::new("1")),
        // Nobody can answer: not a password, and not whether a computer is known.
        ("GIT_ASKPASS", OsStr::new("false")),
        ("SSH_ASKPASS", OsStr::new("false")),
        ("SSH_ASKPASS_REQUIRE", OsStr::new("force")),
    ];
    let output = run(into, &args, b"", &env, LIMIT).await?;
    if !output.ok {
        return Err(failed(&args[2..], &output));
    }
    let head = git(into, &["rev-parse", "--verify", "HEAD"]).await;
    // An empty repository can be copied, but has nothing in it.
    let head = head.map_err(|_| GitError::Address("That repository is empty."))?;
    let tree = git(into, &["ls-tree", "-r", "-l", "-z", "HEAD"]).await?;
    let (mut files, mut all, mut too_large) = (Vec::new(), 0_u64, 0);
    for entry in tree.raw_parts() {
        // `100644 blob <id> <size>`, a tab, and the path. A submodule is a `commit`.
        let Some(at) = entry.iter().position(|b| *b == b'\t') else {
            continue;
        };
        let about = String::from_utf8_lossy(&entry[..at]).into_owned();
        let about: Vec<&str> = about.split_whitespace().collect();
        let size = match about[..] {
            [_, "blob", _, size] => size.parse().unwrap_or(u64::MAX),
            _ => continue,
        };
        if size > MAX_FILE {
            too_large += 1;
            continue;
        }
        all += size;
        files.extend_from_slice(&entry[at + 1..]);
        files.push(0);
    }
    if all > MAX_ALL {
        return Err(GitError::Address(
            "That repository is too large for a library.",
        ));
    }
    let read = run(into, &["read-tree", "HEAD"], b"", &env, LIMIT).await?;
    if !read.ok {
        return Err(failed(&["read-tree"], &read));
    }
    let write = [
        "-c",
        "core.symlinks=false",
        "checkout-index",
        "-z",
        "--stdin",
    ];
    let written = run(into, &write, &files, &env, LIMIT).await?;
    if !written.ok {
        return Err(failed(&write[2..], &written));
    }
    Ok(Copied {
        commit: head.line(),
        too_large,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn an_address_is_safe_or_refused() {
        for fine in [
            "https://git.acme.test/team/pack.git",
            "https://git.acme.test/@team/a:b",
            "ssh://git@git.acme.test:22/pack.git",
            "git@git.acme.test:team/pack.git",
            "file:///srv/pack",
        ] {
            assert!(check_address(fine).is_ok(), "{fine}");
        }
        for bad in [
            "",
            "--upload-pack=x",
            "ext::sh -c x",
            "ext::sh",
            "a@b::x",
            "http://git.acme.test/pack",
            "git://git.acme.test/pack",
            "https://me:pw@git.acme.test/pack",
            "https://token@git.acme.test/pack",
            "https://git.acme.test/pack.git?private_token=abc",
            "ssh://me:pw@git.acme.test/pack",
            "https://",
            "https://git.acme.test/a\nb",
            "/srv/pack",
            "git.acme.test/pack",
        ] {
            assert!(check_address(bad).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn a_copy_has_the_newest_files_and_no_links() {
        let home = tempfile::tempdir().unwrap();
        let (from, into) = (home.path().join("from"), home.path().join("into"));
        fs::create_dir_all(from.join("rules")).unwrap();
        fs::create_dir_all(&into).unwrap();
        let address = format!("file://{}", from.display());
        git(&from, &["init", "--quiet"]).await.unwrap();
        let empty = copy(&address, &into).await.unwrap_err();
        assert!(empty.to_string().contains("empty"), "{empty}");
        fs::remove_dir_all(&into).unwrap();
        fs::create_dir_all(&into).unwrap();

        fs::write(from.join("rules/a.md"), "One.").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", from.join("rules/b.md")).unwrap();
        git(&from, &["add", "."]).await.unwrap();
        let who = ["-c", "user.name=T", "-c", "user.email=t@acme.test"];
        let commit = [&who[..], &["commit", "--quiet", "-m", "One"]].concat();
        git(&from, &commit).await.unwrap();
        let head = git(&from, &["rev-parse", "HEAD"]).await.unwrap().line();

        assert_eq!(copy(&address, &into).await.unwrap().commit, head);
        assert_eq!(fs::read_to_string(into.join("rules/a.md")).unwrap(), "One.");
        #[cfg(unix)]
        assert!(!into.join("rules/b.md").is_symlink());

        let gone = copy("file:///nowhere/at/all", home.path()).await;
        assert!(matches!(gone, Err(GitError::Failed { .. })));
    }
}
