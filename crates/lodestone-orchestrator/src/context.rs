//! Finds what a task should know about its project before it starts.

use std::path::Path;

use lodestone_context::map::{rank, Closeness, Entry};
use lodestone_context::outline::outline;
use lodestone_domain::scope::Scope;
use lodestone_git::{CommittedFile, GitError, Vcs};

/// Most files that are looked at for one task. More would not fit on its map.
const MAX_LOOKED_AT: usize = 200;
/// A longer file is data, or written by a program.
const MAX_BYTES: u64 = 300_000;

/// The files of a commit, as a task should know them.
#[derive(Debug, Clone, Default)]
pub struct Files {
    /// The closest files, the first ones first.
    pub entries: Vec<Entry>,
    /// How many files the map could name.
    pub all: usize,
}

/// Looks at the files of `commit`. `named` are the files that the plan names for the task.
pub async fn look_at_files(
    vcs: &impl Vcs,
    root: &Path,
    commit: &str,
    named: &[String],
    scope: &Scope,
) -> Result<Files, GitError> {
    let committed = vcs.files(root, commit).await?;
    let short = committed.iter().filter(|f| f.bytes <= MAX_BYTES);
    let paths: Vec<String> = short.map(|f| f.path.clone()).collect();
    let mut ranked = rank(&paths, named, scope);
    let all = ranked.len();
    ranked.truncate(MAX_LOOKED_AT);

    let find = |path: &str| committed.iter().find(|f| f.path == path);
    let files: Vec<&CommittedFile> = ranked.iter().filter_map(|f| find(&f.path)).collect();
    let ids: Vec<String> = files.iter().map(|f| f.id.clone()).collect();
    let texts = vcs.texts(root, &ids).await?;
    // Reading a few hundred files takes a moment, and must not hold up other work.
    let read = tokio::task::spawn_blocking(move || {
        let both = ranked.into_iter().zip(texts);
        let entry = |(file, text): (_, Option<String>)| entry(file, text.as_deref());
        both.map(entry).collect()
    });
    let entries = read.await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "the files of a project could not be read for the map");
        Vec::new()
    });
    Ok(Files { entries, all })
}

/// A file without text, such as a picture, is on the map with its name only.
fn entry(file: lodestone_context::map::Ranked, text: Option<&str>) -> Entry {
    let detailed = file.closeness < Closeness::Other;
    let declarations = match text {
        Some(text) if detailed => outline(&file.path, text),
        _ => Vec::new(),
    };
    Entry {
        file,
        purpose: None,
        declarations,
    }
}
