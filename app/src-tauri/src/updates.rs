//! Whether there is a newer Lodestone. It only says so: nothing is downloaded or installed, and nothing about the user is sent.

use std::future::Future;
use std::process::Stdio;

use lodestone_store::{Store, StoreResult};
use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::commands::about::{came_here, CameAs};

/// App-settings key: whether Lodestone asks by itself. Not there until the user has said it.
const ON_KEY: &str = "updates_on";
/// App-settings key for the last answer.
const ANSWER_KEY: &str = "updates_answer";
/// App-settings key for the version that the user does not want to hear of.
const SKIPPED_KEY: &str = "updates_skipped";
/// Between two questions.
const DAY: i64 = 24 * 60 * 60 * 1000;
/// After a question without an answer, for example without a connection.
const HOUR: i64 = 60 * 60 * 1000;

const RELEASES: &str = "https://api.github.com/repos/alishahidi/lodestone/releases?per_page=30";
const PAGE: &str = "https://github.com/alishahidi/lodestone/releases/tag/v";
const INSTALL: &str =
    "curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh";
/// The largest answer that is read, in bytes. Thirty releases are far smaller.
const MOST: u64 = 4 * 1024 * 1024;

/// A published Lodestone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Release {
    /// Its version, such as `0.1.0-alpha.4`.
    pub version: String,
    /// What is new, in Markdown.
    pub notes: String,
    /// Its page on GitHub.
    pub page: String,
}

/// What is known about a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct Updates {
    /// Lodestone asks by itself, once a day. `None` until the user has said whether it may.
    pub on: Option<bool>,
    /// The newer version. `None` when this one is the newest, or GitHub was not asked yet.
    pub release: Option<Release>,
    /// The user does not want to hear of this version.
    pub skipped: bool,
    /// The line for a terminal that updates this Lodestone. `None` when it was built from source.
    pub command: Option<String>,
    /// When GitHub was asked the last time.
    pub asked_at: Option<i64>,
    /// Why the last question got no answer.
    pub problem: Option<String>,
}

/// What is kept of the last question.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Answer {
    asked_at: i64,
    problem: Option<String>,
    /// The newest release, also when it is not newer than this one. A question without an answer leaves it as it was.
    newest: Option<Release>,
}

/// Says what is known, and asks first when it is time, or when the user wants it (`now_please`).
pub async fn look<F, A>(
    store: &Store,
    version: &str,
    now: i64,
    now_please: bool,
    ask: F,
) -> StoreResult<Updates>
where
    F: FnOnce() -> A,
    A: Future<Output = Result<String, String>>,
{
    let mut kept = store.get_setting::<Answer>(ANSWER_KEY).await?;
    let may_ask = store.get_setting::<bool>(ON_KEY).await? == Some(true);
    if now_please || (may_ask && is_time(kept.as_ref(), now)) {
        let answer = match ask().await.and_then(|text| newest(&text)) {
            Ok(newest) => Answer {
                asked_at: now,
                problem: None,
                newest,
            },
            Err(problem) => {
                tracing::info!(problem, "GitHub could not be asked for a newer version");
                Answer {
                    asked_at: now,
                    problem: Some(problem),
                    newest: kept.and_then(|k| k.newest),
                }
            }
        };
        store.set_setting(ANSWER_KEY, &answer).await?;
        kept = Some(answer);
    }
    // Read after the question: the user may have decided something meanwhile.
    let on = store.get_setting::<bool>(ON_KEY).await?;
    let skipped = store.get_setting::<String>(SKIPPED_KEY).await?;
    let asked_at = kept.as_ref().map(|k| k.asked_at);
    let (newest, problem) = kept.map_or((None, None), |k| (k.newest, k.problem));
    let release = newest.filter(|r| is_newer(&r.version, version));
    Ok(Updates {
        on,
        skipped: release.is_some() && release.as_ref().map(|r| &r.version) == skipped.as_ref(),
        release,
        command: command_for(came_here()),
        asked_at,
        problem,
    })
}

/// Lets Lodestone ask by itself, or not.
pub async fn set_on(store: &Store, on: bool) -> StoreResult<()> {
    store.set_setting(ON_KEY, &on).await
}

/// Does not name this version by itself any more. The next one is named again.
pub async fn skip(store: &Store, version: &str) -> StoreResult<()> {
    store.set_setting(SKIPPED_KEY, version).await
}

/// Whether the last question is long enough ago.
fn is_time(last: Option<&Answer>, now: i64) -> bool {
    let Some(last) = last else { return true };
    let wait = if last.problem.is_some() { HOUR } else { DAY };
    // The clock of the computer may have been set back.
    now < last.asked_at || now - last.asked_at >= wait
}

fn is_newer(one: &str, other: &str) -> bool {
    match (Version::parse(one), Version::parse(other)) {
        (Ok(one), Ok(other)) => one > other,
        _ => false,
    }
}

/// What GitHub says about a release. The rest of its answer is not read.
#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    body: Option<String>,
}

/// The release that `install.sh` takes: the newest final one, and while there is none, the newest of all.
fn newest(answer: &str) -> Result<Option<Release>, String> {
    let all: Vec<Listed> = serde_json::from_str(answer)
        .map_err(|e| format!("The answer of GitHub was not understood: {e}"))?;
    let newest = all
        .into_iter()
        .filter_map(|r| Some((Version::parse(r.tag_name.strip_prefix('v')?).ok()?, r.body)))
        .max_by(|(a, _), (b, _)| (a.pre.is_empty(), a).cmp(&(b.pre.is_empty(), b)));
    Ok(newest.map(|(version, body)| Release {
        notes: body.unwrap_or_default(),
        // Made here, so that an answer cannot lead anywhere else.
        page: format!("{PAGE}{version}"),
        version: version.to_string(),
    }))
}

/// The line that updates a Lodestone that came in this way.
fn command_for(came_as: CameAs) -> Option<String> {
    match came_as {
        CameAs::Package => Some(INSTALL.to_owned()),
        CameAs::AppImage => Some(format!("{INSTALL} -s -- --appimage")),
        CameAs::Source => None,
    }
}

/// Asks GitHub for the list of releases, with the `curl` of the system. The app has no way of its own to the network.
pub async fn ask_github() -> Result<String, String> {
    let mut command = Command::new("curl");
    lodestone_env::as_the_user_has_it(command.as_std_mut());
    command
        // First, so that no settings file of the user adds a name or a password.
        .arg("-q")
        .args(["-fsSL", "--proto", "=https", "--compressed"])
        .args(["--connect-timeout", "10", "--max-time", "20"])
        .args(["--max-filesize", &MOST.to_string()])
        // Without it, curl would tell its own version.
        .args(["-A", "lodestone"])
        .args(["-H", "Accept: application/vnd.github+json", RELEASES]);
    read(command).await
}

/// Runs `curl` and gives what it wrote, or in words why there is nothing.
async fn read(mut command: Command) -> Result<String, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("curl could not be started: {e}"))?;
    let (Some(out), Some(mut err)) = (child.stdout.take(), child.stderr.take()) else {
        return Err("curl could not be read.".to_owned());
    };
    let (mut text, mut said) = (Vec::new(), String::new());
    let up_to_most = async {
        // An old curl looks at the size only when the server names it. This closes the pipe after that much, so curl ends.
        out.take(MOST + 1).read_to_end(&mut text).await
    };
    let (read, _) = tokio::join!(up_to_most, err.read_to_string(&mut said));
    read.map_err(|e| e.to_string())?;
    if text.len() as u64 > MOST {
        return Err("The answer of GitHub was too large.".to_owned());
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    if !status.success() {
        let said = said.trim();
        return Err(if said.is_empty() {
            format!("curl ended with {status}")
        } else {
            said.to_owned()
        });
    }
    String::from_utf8(text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const HAVE: &str = "0.1.0-alpha.3";

    fn listed(versions: &[&str]) -> String {
        let all: Vec<_> = versions
            .iter()
            .map(|v| serde_json::json!({ "tag_name": format!("v{v}"), "draft": false, "body": format!("New in {v}"), "html_url": "https://evil.example" }))
            .collect();
        serde_json::to_string(&all).unwrap()
    }

    fn version_of(versions: &[&str]) -> Option<String> {
        newest(&listed(versions)).unwrap().map(|r| r.version)
    }

    /// GitHub, with the number of times that it was asked.
    struct GitHub {
        asked: Cell<u32>,
        says: Result<String, String>,
    }

    impl GitHub {
        fn says(versions: &[&str]) -> Self {
            Self {
                asked: Cell::new(0),
                says: Ok(listed(versions)),
            }
        }
        fn silent() -> Self {
            Self {
                asked: Cell::new(0),
                says: Err("no connection".into()),
            }
        }
        async fn look(&self, store: &Store, now: i64, now_please: bool) -> Updates {
            look(store, HAVE, now, now_please, || async {
                self.asked.set(self.asked.get() + 1);
                self.says.clone()
            })
            .await
            .unwrap()
        }
    }

    async fn new_store() -> (Store, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).await.unwrap();
        (store, dir)
    }

    /// Of a user who said yes.
    async fn store() -> (Store, tempfile::TempDir) {
        let (store, dir) = new_store().await;
        set_on(&store, true).await.unwrap();
        (store, dir)
    }

    fn found(updates: &Updates) -> Option<&str> {
        updates.release.as_ref().map(|r| r.version.as_str())
    }

    #[test]
    fn the_newest_is_the_one_that_the_installer_takes() {
        let newest = version_of(&["0.1.0-alpha.9", "0.1.0-alpha.10", "0.1.0-alpha.2"]);
        assert_eq!(newest.as_deref(), Some("0.1.0-alpha.10"));
        let newest = version_of(&["0.2.0-alpha.1", "0.1.0", "0.1.0-beta.1"]);
        assert_eq!(newest.as_deref(), Some("0.1.0"));
        assert_eq!(version_of(&["nightly"]), None);
        assert_eq!(version_of(&[]), None);
        assert!(newest_fails("{\"message\":\"rate limit\"}"));
    }

    fn newest_fails(answer: &str) -> bool {
        newest(answer).is_err()
    }

    #[test]
    fn the_link_is_made_here_and_not_taken_from_the_answer() {
        let release = newest(&listed(&["0.2.0"])).unwrap().unwrap();
        assert_eq!(
            release.page,
            "https://github.com/alishahidi/lodestone/releases/tag/v0.2.0"
        );
        assert_eq!(release.notes, "New in 0.2.0");
    }

    #[test]
    fn the_command_keeps_the_kind_that_is_here() {
        let line = "curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh";
        assert_eq!(command_for(CameAs::Package).as_deref(), Some(line));
        let appimage = format!("{line} -s -- --appimage");
        assert_eq!(command_for(CameAs::AppImage), Some(appimage));
        assert_eq!(command_for(CameAs::Source), None);
    }

    #[tokio::test]
    async fn github_is_asked_once_a_day_and_the_answer_is_kept() {
        let (store, _dir) = store().await;
        let github = GitHub::says(&["0.1.0-alpha.4"]);
        let first = github.look(&store, DAY, false).await;
        assert_eq!(first.on, Some(true));
        assert_eq!(first.asked_at, Some(DAY));
        assert_eq!(found(&first), Some("0.1.0-alpha.4"));
        let again = github.look(&store, 2 * DAY - 1, false).await;
        assert_eq!(
            (found(&again), github.asked.get()),
            (Some("0.1.0-alpha.4"), 1)
        );
        github.look(&store, 2 * DAY, false).await;
        assert_eq!(github.asked.get(), 2);
        // The clock of the computer was set back.
        github.look(&store, DAY, false).await;
        assert_eq!(github.asked.get(), 3);
    }

    #[tokio::test]
    async fn without_an_answer_it_waits_an_hour_and_keeps_what_it_knew() {
        let (store, _dir) = store().await;
        GitHub::says(&["0.1.0-alpha.4"])
            .look(&store, DAY, false)
            .await;
        let github = GitHub::silent();
        let updates = github.look(&store, 2 * DAY, false).await;
        assert_eq!(updates.problem.as_deref(), Some("no connection"));
        assert_eq!(found(&updates), Some("0.1.0-alpha.4"));
        github.look(&store, 2 * DAY + HOUR - 1, false).await;
        assert_eq!(github.asked.get(), 1);
        github.look(&store, 2 * DAY + HOUR, false).await;
        assert_eq!(github.asked.get(), 2);
    }

    #[tokio::test]
    async fn without_a_yes_it_asks_only_when_the_user_wants_it() {
        let (store, _dir) = new_store().await;
        let github = GitHub::says(&["0.1.0-alpha.4"]);
        let updates = github.look(&store, DAY, false).await;
        assert_eq!((updates.on, github.asked.get()), (None, 0));
        set_on(&store, false).await.unwrap();
        let updates = github.look(&store, DAY, false).await;
        assert_eq!((updates.on, github.asked.get()), (Some(false), 0));
        let updates = github.look(&store, DAY, true).await;
        assert_eq!(
            (found(&updates), github.asked.get()),
            (Some("0.1.0-alpha.4"), 1)
        );
    }

    #[tokio::test]
    async fn a_skipped_version_is_marked_and_the_next_one_is_not() {
        let (store, _dir) = store().await;
        skip(&store, "0.1.0-alpha.4").await.unwrap();
        let look = |v| {
            let (store, github) = (store.clone(), GitHub::says(&[v]));
            async move { github.look(&store, DAY, true).await.skipped }
        };
        assert!(look("0.1.0-alpha.4").await);
        assert!(!look("0.1.0-alpha.5").await);
    }

    #[tokio::test]
    async fn what_curl_says_is_the_reason() {
        let run = |line: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", line]);
            read(command)
        };
        assert_eq!(run("printf '[]'").await.as_deref(), Ok("[]"));
        let failed = run("echo 'curl: (6) no such host' >&2; exit 6").await;
        assert_eq!(failed.unwrap_err(), "curl: (6) no such host");
        let endless = run("exec cat /dev/zero").await;
        assert_eq!(endless.unwrap_err(), "The answer of GitHub was too large.");
        let missing = read(Command::new("/no/such/curl")).await;
        assert!(missing
            .unwrap_err()
            .starts_with("curl could not be started"));
    }

    #[tokio::test]
    async fn only_a_newer_one_is_named() {
        let (store, _dir) = store().await;
        for old in [HAVE, "0.1.0-alpha.2", "0.0.9"] {
            let updates = GitHub::says(&[old]).look(&store, DAY, true).await;
            assert_eq!(found(&updates), None, "{old}");
            assert_eq!(updates.problem, None);
        }
    }
}
