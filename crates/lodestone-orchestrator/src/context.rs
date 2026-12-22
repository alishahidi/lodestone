//! Finds what a task should know about its project before it starts.

use std::collections::HashMap;
use std::path::Path;

use lodestone_context::map::{draw, rank, Closeness, Entry, Map, Ranked};
use lodestone_context::outline::outline;
use lodestone_context::packet::Piece;
use lodestone_context::purpose::{one_line, own_purpose};
use lodestone_domain::purposes::{FilePurpose, PurposesAnswer};
use lodestone_domain::scope::Scope;
use lodestone_domain::{DocumentKind, Project, Task};
use lodestone_git::{CommittedFile, GitError, Vcs, Worktree};
use lodestone_planner::documents::{DocumentError, Documents};
use lodestone_planner::run::{Planner, PlanningEvent};
use lodestone_runner::AgentRunner;
use lodestone_store::Store;
use tokio::sync::Mutex;

use crate::run::TaskError;
use crate::stop::Stop;

/// Most files that are looked at for one task. More would not fit on its map.
const MAX_LOOKED_AT: usize = 200;
/// A longer file is data, or written by a program.
const MAX_BYTES: u64 = 300_000;
/// Most tokens of a map.
const MAX_MAP: usize = 2_000;
/// Fewer files without a purpose are not worth a run: it costs more than the lines save.
const MIN_ASKED: usize = 5;
/// Most files in one question.
const MAX_ASKED: usize = 40;
/// Most characters of a file in a question.
const MAX_START: usize = 1_200;

/// The files of a commit, as a task should know them.
#[derive(Debug, Clone, Default)]
pub struct Files {
    /// The closest files, the first ones first.
    pub looked_at: Vec<LookedAt>,
    /// How many files the map could name.
    pub all: usize,
}

/// A file whose content was looked at.
#[derive(Debug, Clone)]
pub struct LookedAt {
    /// Its place on the map.
    pub entry: Entry,
    /// Git's name for its content.
    id: String,
    /// Its beginning. Empty for a picture and other files without text.
    start: String,
    /// Its purpose is from the file itself, or from this very content.
    is_known: bool,
}

impl Files {
    /// The map, in at most about `limit` tokens.
    pub fn map(&self, limit: usize) -> Map {
        let entries: Vec<Entry> = self.looked_at.iter().map(|f| f.entry.clone()).collect();
        draw(&entries, self.all, limit)
    }

    /// Takes the purposes that are kept. One of an earlier content is better than none.
    fn take(&mut self, kept: Vec<FilePurpose>) {
        let mut kept: HashMap<String, FilePurpose> =
            kept.into_iter().map(|p| (p.path.clone(), p)).collect();
        for file in self.looked_at.iter_mut().filter(|f| !f.is_known) {
            if let Some(p) = kept.remove(&file.entry.file.path) {
                file.is_known = p.content_id == file.id;
                file.entry.purpose = one_line(&p.purpose);
            }
        }
    }

    /// The files on the map that somebody should be asked about.
    fn unknown(&self) -> Vec<&LookedAt> {
        let on_map = self.looked_at.iter().take(self.map(MAX_MAP).files);
        let asked = on_map.filter(|f| !f.is_known && !f.start.trim().is_empty());
        asked.take(MAX_ASKED).collect()
    }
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

    let by_path: HashMap<&str, &CommittedFile> =
        committed.iter().map(|f| (f.path.as_str(), f)).collect();
    let id = |file: &Ranked| by_path.get(file.path.as_str()).map(|f| f.id.clone());
    let ids: Vec<String> = ranked.iter().filter_map(id).collect();
    let texts = vcs.texts(root, &ids).await?;
    // Reading a few hundred files takes a moment, and must not hold up other work.
    let read = tokio::task::spawn_blocking(move || {
        let all = ranked.into_iter().zip(ids).zip(texts);
        all.map(|((file, id), text)| look_at(file, id, &text.unwrap_or_default()))
            .collect()
    });
    let looked_at = read.await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "the files of a project could not be read for the map");
        Vec::new()
    });
    Ok(Files { looked_at, all })
}

fn look_at(file: Ranked, id: String, text: &str) -> LookedAt {
    let detailed = file.closeness < Closeness::Other;
    let declarations = if detailed {
        outline(&file.path, text)
    } else {
        Vec::new()
    };
    let purpose = own_purpose(&file.path, text);
    LookedAt {
        is_known: purpose.is_some(),
        id,
        start: text.chars().take(MAX_START).collect(),
        entry: Entry {
            file,
            purpose,
            declarations,
        },
    }
}

/// The rules and the architecture of a project.
pub(crate) async fn documents(
    store: &Store,
    project: &Project,
) -> Result<(Piece, Piece), DocumentError> {
    let documents = Documents::new(store, project);
    let rules = documents.open(DocumentKind::Rules).await?;
    let rules = rules.and_then(|d| d.content);
    let architecture = documents.open(DocumentKind::Architecture).await?;
    let architecture = architecture.and_then(|d| d.content);
    let rules = Piece::rules(rules.as_deref());
    Ok((rules, Piece::architecture(architecture.as_deref())))
}

/// What the tasks that this one depends on did.
pub(crate) fn dependencies(task: &Task, all: &[Task]) -> Piece {
    let needed = all.iter().filter(|t| task.depends_on.contains(&t.id));
    let done = needed.filter_map(|t| {
        let summary = t.summary.as_deref()?;
        Some((t.key.as_str(), t.title.as_str(), summary))
    });
    Piece::dependencies(&done.collect::<Vec<_>>())
}

/// Draws the maps of tasks. Clones share the lock.
pub(crate) struct Mapper<'a, R, V> {
    pub planner: &'a Planner<R>,
    pub vcs: &'a V,
    /// Two tasks that start together ask only once.
    pub asking: &'a Mutex<()>,
    pub stop: &'a Stop,
}

impl<R: AgentRunner, V: Vcs> Mapper<'_, R, V> {
    /// The map for a task that starts in `tree`, as a part of its packet. When many files do not say themselves what they are
    /// for, a cheap model is asked, once for each content. Without its answer the map has less.
    pub async fn map(
        &self,
        project: &Project,
        task: &Task,
        tree: &Worktree,
        on_event: &mut (impl FnMut(PlanningEvent) + Send),
    ) -> Result<Piece, TaskError> {
        let root = Path::new(&project.root_path);
        // It was read when the task started. Without a scope the map only has another order.
        let scope = Scope::new(&task.scope_paths)
            .or_else(|_| Scope::new(&[]))
            .map_err(|e| TaskError::NotReady(e.to_string()))?;
        let look = look_at_files(self.vcs, root, &tree.base, &task.context_files, &scope);
        let mut files = look.await?;
        let store = self.planner.store();

        let _asking = self.stop.or(self.asking.lock()).await?;
        files.take(store.file_purposes(&project.id).await?);
        let unknown = files.unknown();
        if unknown.len() >= MIN_ASKED {
            let question = question(&unknown);
            let mut heard = |event| {
                self.stop.follow(&event);
                on_event(event);
            };
            let ask = self
                .planner
                .purposes(project, task, &tree.path, &question, &mut heard);
            let answer = ask.await;
            self.stop.check()?;
            match answer {
                Ok(answer) => {
                    let purposes = purposes(&unknown, &answer);
                    store.keep_file_purposes(&project.id, &purposes).await?;
                    files.take(purposes);
                }
                // What is wrong will also stop the work itself, and is told then.
                Err(e) => tracing::warn!(error = %e, "nobody could say what the files are for"),
            }
        }
        Ok(Piece::map(&files.map(MAX_MAP), files.all))
    }
}

/// The files with their beginnings, as text for the prompt.
fn question(files: &[&LookedAt]) -> String {
    let one = |f: &&LookedAt| {
        let path = &f.entry.file.path;
        format!("<file path=\"{path}\">\n{}\n</file>", f.start.trim_end())
    };
    files.iter().map(one).collect::<Vec<_>>().join("\n")
}

/// What was answered about each file that was asked for. A file that was left out is not asked for
/// again until it changes.
fn purposes(asked: &[&LookedAt], answer: &PurposesAnswer) -> Vec<FilePurpose> {
    let said = |path: &str| {
        let found = answer.files.iter().find(|a| a.path == path);
        found.and_then(|a| one_line(&a.purpose)).unwrap_or_default()
    };
    let one = |f: &&LookedAt| FilePurpose {
        path: f.entry.file.path.clone(),
        content_id: f.id.clone(),
        purpose: said(&f.entry.file.path),
    };
    asked.iter().map(one).collect()
}
