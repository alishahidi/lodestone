//! Runs the `git` program so that nothing in a repository's setup can surprise us.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Longer than git needs for the checkout of a very large project.
const LIMIT: Duration = Duration::from_secs(600);

/// Why git could not do something. The texts are for people.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    /// Git is not there, or could not be started.
    #[error("Git could not be started: {0}")]
    Start(#[from] std::io::Error),
    /// Git took too long.
    #[error("git {command} did not finish in {minutes} minutes.")]
    TimedOut {
        /// The subcommand.
        command: String,
        /// How long it had.
        minutes: u64,
    },
    /// An address that Lodestone does not copy from.
    #[error("{0}")]
    Address(&'static str),
    /// Git refused.
    #[error("git {command} failed: {reason}")]
    Failed {
        /// The subcommand.
        command: String,
        /// What git said.
        reason: String,
    },
    /// The project is not a repository.
    #[error(
        "This project is not a git repository. Run \"git init\" in it and make a first commit."
    )]
    NoRepository,
    /// The project is a folder inside a repository.
    #[error("This project is a folder inside the repository {}. Add the whole repository as the project instead.", .0.display())]
    InsideRepository(PathBuf),
    /// There is nothing to start from.
    #[error("This repository has no commit yet. Make a first commit, so there is something to start from.")]
    NoCommit,
    /// Moving the branch would change what the person sees in their own folder.
    #[error("The branch {branch} is checked out in {}. Switch to another branch there, so Lodestone can add to it.", .path.display())]
    CheckedOut {
        /// The branch.
        branch: String,
        /// Where it is checked out.
        path: PathBuf,
    },
    /// The branch does not end where it should, so moving it would lose something.
    #[error("The branch {branch} was changed by somebody else, or deleted. Nothing was moved.")]
    MovedOn {
        /// The branch.
        branch: String,
    },
    /// The commit is on other branches too, so taking it off one branch does not undo it.
    #[error("The change is on {} already. Undo it there yourself, for example with \"git revert\".", .0.join(", "))]
    Elsewhere(Vec<String>),
    /// Lodestone did not do it, because it would lose something or not fit. Nothing changed.
    #[error("{0}")]
    Refused(String),
    /// The user's folder is not where the work can go now. Nothing changed, and it can be done later.
    #[error("{0}")]
    FolderWaits(String),
    /// Git does not know whose commits these are.
    #[error("Git does not know your name yet. Set it with \"git config --global user.name\" and \"git config --global user.email\".")]
    NoIdentity,
}

/// What a git command gave.
pub(crate) struct Output {
    pub(crate) ok: bool,
    pub(crate) stdout: Vec<u8>,
    stderr: String,
}

impl Output {
    /// The first line, without its end.
    pub(crate) fn line(&self) -> String {
        let text = String::from_utf8_lossy(&self.stdout);
        text.lines().next().unwrap_or_default().to_owned()
    }

    /// Everything it wrote. Bytes that are no text become a sign for that.
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// The parts between zero bytes. Paths can hold anything else.
    pub(crate) fn parts(&self) -> Vec<String> {
        self.raw_parts()
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .collect()
    }

    /// Like [`Self::parts`], for paths that git gets back: some are no text.
    pub(crate) fn raw_parts(&self) -> impl Iterator<Item = &[u8]> {
        self.stdout.split(|b| *b == 0).filter(|p| !p.is_empty())
    }

    /// What git said about a failure.
    pub(crate) fn said(&self) -> &str {
        self.stderr.trim()
    }
}

/// A path as git writes it. Only on Unix can it be no text.
pub(crate) fn path_of(name: &[u8]) -> PathBuf {
    #[cfg(unix)]
    return <OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(name).into();
    #[cfg(not(unix))]
    return String::from_utf8_lossy(name).into_owned().into();
}

/// A project that is checked out in part. Git would then not take in a new file outside that part,
/// and not put it back either. Files there that nobody touched stay away without it too.
const IN_PART: &str = "core.sparseCheckout=false";

/// Settings that win over the repository's and the person's.
const SETTINGS: [&str; 8] = [
    "core.fsmonitor=false",
    "rebase.autoStash=false",
    "rebase.updateRefs=false",
    "gc.auto=0",
    // Git would look for the files of submodules, and a task's worktree has none.
    "submodule.recurse=false",
    // Git would refuse a file whose line ends it changes.
    "core.safecrlf=false",
    // With `index.skipHash` the shared part of every index has one name. A copy of the index would
    // write over that of the worktree, and changes would not be seen.
    "core.splitIndex=false",
    // A patch names a Persian file as it is, and not as numbers that no list has.
    "core.quotePath=false",
];

/// Settings for what Lodestone does by itself.
const ALONE: [&str; 2] = [
    // A commit of Lodestone starts no program of the repository. The verifier does the checking.
    "core.hooksPath=/dev/null",
    // Signing can wait for a password that nobody types.
    "commit.gpgSign=false",
];

/// Runs git in `folder` and gives what came of it, also when it failed.
pub(crate) async fn try_git<S: AsRef<OsStr>>(
    folder: &Path,
    args: &[S],
    input: &str,
) -> Result<Output, GitError> {
    // Only a repository right here counts. One around the folder is not ours.
    let above = folder.parent().unwrap_or(folder).as_os_str();
    let env = [("GIT_CEILING_DIRECTORIES", above)];
    run(folder, args, input.as_bytes(), &env, LIMIT).await
}

/// Like [`try_git`], but git does not get what is missing from another computer. A clone can leave
/// contents out until they are needed, and gets them one by one.
pub(crate) async fn try_git_here<S: AsRef<OsStr>>(
    folder: &Path,
    args: &[S],
    input: &str,
) -> Result<Output, GitError> {
    let above = folder.parent().unwrap_or(folder).as_os_str();
    let env = [
        ("GIT_CEILING_DIRECTORIES", above),
        ("GIT_NO_LAZY_FETCH", OsStr::new("1")),
    ];
    run(folder, args, input.as_bytes(), &env, LIMIT).await
}

/// Longer than a small question takes, also on a slow disk.
const LOOK_LIMIT: Duration = Duration::from_secs(10);

/// Like [`try_git_here`], for a small question on which somebody waits.
pub(crate) async fn look<S: AsRef<OsStr>>(folder: &Path, args: &[S]) -> Result<Output, GitError> {
    let above = folder.parent().unwrap_or(folder).as_os_str();
    let env = [
        ("GIT_CEILING_DIRECTORIES", above),
        ("GIT_NO_LAZY_FETCH", OsStr::new("1")),
    ];
    run(folder, args, b"", &env, LOOK_LIMIT).await
}

/// Where the repository begins that a folder without one of its own is in.
pub(crate) async fn repository_around(folder: &Path) -> Result<Output, GitError> {
    run(folder, &["rev-parse", "--show-toplevel"], b"", &[], LIMIT).await
}

/// Like [`git`], with these in its environment, such as another file as the index.
pub(crate) async fn git_with<S: AsRef<OsStr>>(
    folder: &Path,
    args: &[S],
    env: &[(&str, &OsStr)],
) -> Result<Output, GitError> {
    git_told(folder, args, b"", env).await
}

/// Like [`git_with`], for a command that reads `input`.
pub(crate) async fn git_told<S: AsRef<OsStr>>(
    folder: &Path,
    args: &[S],
    input: &[u8],
    env: &[(&str, &OsStr)],
) -> Result<Output, GitError> {
    let above = folder.parent().unwrap_or(folder).as_os_str();
    let env = [env, &[("GIT_CEILING_DIRECTORIES", above)]].concat();
    let output = run(folder, args, input, &env, LIMIT).await?;
    if output.ok {
        return Ok(output);
    }
    Err(failed(args, &output))
}

pub(crate) async fn run<S: AsRef<OsStr>>(
    folder: &Path,
    args: &[S],
    input: &[u8],
    env: &[(&str, &OsStr)],
    limit: Duration,
) -> Result<Output, GitError> {
    run_with(&ALONE, folder, args, input, env, limit).await
}

/// Runs what the user clicked in their own folder. Their hooks and their signing count, as in a terminal.
pub(crate) async fn run_for_user<S: AsRef<OsStr>>(
    folder: &Path,
    args: &[S],
    input: &[u8],
) -> Result<Output, GitError> {
    let above = folder.parent().unwrap_or(folder).as_os_str();
    let env = [
        ("GIT_CEILING_DIRECTORIES", above),
        ("GIT_LITERAL_PATHSPECS", OsStr::new("1")),
        ("SSH_ASKPASS_REQUIRE", OsStr::new("never")),
    ];
    run_with(&[], folder, args, input, &env, LIMIT).await
}

async fn run_with<S: AsRef<OsStr>>(
    settings: &[&str],
    folder: &Path,
    args: &[S],
    input: &[u8],
    env: &[(&str, &OsStr)],
    limit: Duration,
) -> Result<Output, GitError> {
    let mut command = Command::new("git");
    lodestone_env::as_the_user_has_it(command.as_std_mut());
    for setting in SETTINGS.iter().chain(settings) {
        command.args(["-c", setting]);
    }
    // A new worktree is still made with the same part as the project.
    if name_of(args) != "worktree" {
        command.args(["-c", IN_PART]);
    }
    command
        .args(args)
        .current_dir(folder)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Set when Lodestone is started from a git hook: they would point to another repository.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(name);
    }
    command.envs(env.iter().copied());
    let mut child = command.spawn()?;
    let stdin = child.stdin.take();
    let write = async {
        if let Some(mut stdin) = stdin {
            // Git may end without reading it. Then its own message says why.
            let _ = stdin.write_all(input).await;
        }
    };
    // Both at once: git may wait for its output to be read before it reads on.
    let work = async { tokio::join!(child.wait_with_output(), write).0 };
    let done = tokio::time::timeout(limit, work).await;
    let output = done.map_err(|_| GitError::TimedOut {
        command: name_of(args),
        minutes: limit.as_secs() / 60,
    })??;
    Ok(Output {
        ok: output.status.success(),
        stdout: output.stdout,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Like [`try_git`], for a command that must succeed.
pub(crate) async fn git<S: AsRef<OsStr>>(folder: &Path, args: &[S]) -> Result<Output, GitError> {
    let output = try_git(folder, args, "").await?;
    if output.ok {
        return Ok(output);
    }
    Err(failed(args, &output))
}

pub(crate) fn failed<S: AsRef<OsStr>>(args: &[S], output: &Output) -> GitError {
    GitError::Failed {
        command: name_of(args),
        reason: output.said().to_owned(),
    }
}

fn name_of<S: AsRef<OsStr>>(args: &[S]) -> String {
    let first = args.first().map(|a| a.as_ref().to_string_lossy());
    first.unwrap_or_default().into_owned()
}
