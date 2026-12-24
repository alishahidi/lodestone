//! Sessions that the user starts themselves with `lodestone claude`. They tell Lodestone's window through a socket file in
//! its data folder that they run. A port could be reached by every program of this computer; this file only by the user's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use lodestone_domain::text::one_line;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The name of the socket file.
const SOCKET: &str = "own-sessions.sock";
/// Longest line of a report.
#[cfg(unix)]
const MAX_REPORT: u64 = 16 * 1024;
/// Most sessions that are shown.
const MAX_SESSIONS: usize = 50;
/// Most characters of a text in a report.
const MAX_TEXT: usize = 500;
/// How often a session tells how it goes.
pub const EVERY: Duration = Duration::from_secs(3);

/// The tokens of a session, as Claude Code writes them down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OwnTokens {
    /// What was read anew.
    pub input: i64,
    /// What was written.
    pub output: i64,
    /// What was put into the cache.
    pub cache_write: i64,
    /// What was read from the cache.
    pub cache_read: i64,
}

/// A session that the user started, as it reports itself. It says nothing of what is spoken there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OwnSession {
    /// Names it as long as it runs.
    pub id: String,
    /// The folder it works in.
    pub folder: String,
    /// Whether Lodestone's guard is asked there.
    pub guarded: bool,
    /// When it began, in milliseconds.
    pub started_at: i64,
    /// What it used so far. `None` when that cannot be known.
    pub tokens: Option<OwnTokens>,
}

/// The sessions that run now. Clones look at the same ones.
#[derive(Debug, Clone, Default)]
pub struct OwnSessions(Arc<Mutex<HashMap<u64, OwnSession>>>);

impl OwnSessions {
    /// Those that run now, the oldest first.
    pub fn now(&self) -> Vec<OwnSession> {
        let mut all: Vec<_> = self.lock().values().cloned().collect();
        all.sort_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
        all
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, OwnSession>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes a report.
    fn note(&self, connection: u64, mut session: OwnSession) {
        session.id = one_line(&session.id, MAX_TEXT);
        session.folder = one_line(&session.folder, MAX_TEXT);
        let mut all = self.lock();
        if all.len() < MAX_SESSIONS || all.contains_key(&connection) {
            all.insert(connection, session);
        }
    }
}

/// Listens for sessions until the app ends. Only one Lodestone may do this for
/// a data folder.
#[cfg(unix)]
pub async fn listen(data_dir: &Path, sessions: OwnSessions) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

    let path = data_dir.join(SOCKET);
    // The last Lodestone left it. Nobody listens there any more.
    if let Err(e) = std::fs::remove_file(&path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(e);
        }
    }
    let listener = tokio::net::UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    for connection in 0_u64.. {
        let (stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                tracing::warn!(error = %e, "a session of the user was not heard");
                tokio::time::sleep(EVERY).await;
                continue;
            }
        };
        let sessions = sessions.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stream);
            let mut line = Vec::new();
            loop {
                line.clear();
                let mut part = (&mut reader).take(MAX_REPORT);
                let read = part.read_until(b'\n', &mut line).await;
                if !matches!(read, Ok(n) if n > 0) || line.last() != Some(&b'\n') {
                    break;
                }
                let Ok(session) = serde_json::from_slice(&line) else {
                    break;
                };
                sessions.note(connection, session);
            }
            // It ended, in whatever way.
            sessions.lock().remove(&connection);
        });
    }
    Ok(())
}

/// Tells Lodestone's window about a session until this is dropped. It works also when the window opens later, or never.
#[cfg(unix)]
pub async fn report(data_dir: &Path, mut session: OwnSession, mut used: Option<Used>) {
    use tokio::io::AsyncWriteExt;

    let path = data_dir.join(SOCKET);
    let mut stream = None;
    loop {
        if let Some(used) = &mut used {
            session.tokens = Some(used.look());
        }
        if stream.is_none() {
            stream = tokio::net::UnixStream::connect(&path).await.ok();
        }
        if let (Some(open), Ok(mut line)) = (&mut stream, serde_json::to_vec(&session)) {
            line.push(b'\n');
            if open.write_all(&line).await.is_err() {
                // The window was closed.
                stream = None;
            }
        }
        tokio::time::sleep(EVERY).await;
    }
}

/// Counts what a session used, from the file in which Claude Code writes it down. Only numbers are taken from it.
#[derive(Debug)]
pub struct Used {
    projects: PathBuf,
    session: String,
    read: HashMap<PathBuf, u64>,
    messages: HashMap<String, OwnTokens>,
}

impl Used {
    /// For the session with this id. `config` is Claude Code's own folder, such as `~/.claude`.
    pub fn new(config: &Path, session: &str) -> Self {
        Self {
            projects: config.join("projects"),
            session: session.to_owned(),
            read: HashMap::new(),
            messages: HashMap::new(),
        }
    }

    /// The files of the session and of its subagents.
    fn files(&self) -> Vec<PathBuf> {
        let list = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut files = Vec::new();
        for project in list(&self.projects) {
            let own = project.path().join(format!("{}.jsonl", self.session));
            files.extend(Some(own).filter(|f| f.is_file()));
            let agents = project.path().join(&self.session).join("subagents");
            let is_log = |f: &PathBuf| f.extension().is_some_and(|e| e == "jsonl");
            files.extend(list(&agents).map(|f| f.path()).filter(is_log));
        }
        files
    }

    /// Reads what is new, and gives the sum.
    pub fn look(&mut self) -> OwnTokens {
        use std::io::{BufRead, BufReader, Seek, SeekFrom};
        for path in self.files() {
            let Ok(file) = std::fs::File::open(&path) else {
                continue;
            };
            let mut reader = BufReader::new(file);
            let at = self.read.entry(path).or_default();
            if reader.seek(SeekFrom::Start(*at)).is_err() {
                continue;
            }
            let mut line = Vec::new();
            // A line that is not whole yet is left for the next time.
            while matches!(reader.read_until(b'\n', &mut line), Ok(n) if n > 0)
                && line.last() == Some(&b'\n')
            {
                *at += line.len() as u64;
                if let Some((id, tokens)) = tokens_of(&line) {
                    // A message stands there once for each of its parts, every time with all of its tokens so far.
                    self.messages.insert(id, tokens);
                }
                line.clear();
            }
        }
        self.messages
            .values()
            .fold(OwnTokens::default(), |sum, t| OwnTokens {
                input: sum.input.saturating_add(t.input),
                output: sum.output.saturating_add(t.output),
                cache_write: sum.cache_write.saturating_add(t.cache_write),
                cache_read: sum.cache_read.saturating_add(t.cache_read),
            })
    }
}

fn tokens_of(line: &[u8]) -> Option<(String, OwnTokens)> {
    let line: Value = serde_json::from_slice(line).ok()?;
    let message = line
        .get("message")
        .filter(|_| line["type"] == "assistant")?;
    let usage = message.get("usage")?;
    let count = |key: &str| usage[key].as_i64().unwrap_or(0).max(0);
    let tokens = OwnTokens {
        input: count("input_tokens"),
        output: count("output_tokens"),
        cache_write: count("cache_creation_input_tokens"),
        cache_read: count("cache_read_input_tokens"),
    };
    Some((message["id"].as_str()?.to_owned(), tokens))
}
