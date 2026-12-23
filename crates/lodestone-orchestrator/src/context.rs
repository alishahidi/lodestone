//! Finds what a task should know about its project before it starts.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use lodestone_context::map::{draw, rank, Entry, Map, Ranked};
use lodestone_context::outline::outline;
use lodestone_context::packet::Piece;
use lodestone_context::purpose::{one_line, own_purpose};
use lodestone_context::secrets::mask;
use lodestone_domain::links::seen_from_here;
use lodestone_domain::messages::quoted;
use lodestone_domain::purposes::{FilePurpose, PurposesAnswer};
use lodestone_domain::research::in_short;
use lodestone_domain::scope::Scope;
use lodestone_domain::{
    DocumentKind, Id, MessageState, Project, ProjectMessage, Task, ToldProject,
};
use lodestone_git::{CommittedFile, GitError, Vcs, Worktree};
use lodestone_planner::documents::{DocumentError, Documents};
use lodestone_planner::run::{Planner, PlanningError, PlanningEvent};
use lodestone_runner::AgentRunner;
use lodestone_store::{Store, StoreError};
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
/// Most characters of what a file declares in a question.
const MAX_DECLARED: usize = 1_200;
/// How long files may take to be read for one map. The rest is only named.
const MAX_READING: Duration = Duration::from_secs(5);
/// How long nobody is asked again about a project after a question without a useful answer.
const PAUSE: Duration = Duration::from_secs(60 * 60);

/// Held while files are asked about, so that two tasks that start together ask only once. By project,
/// when a question last had no useful answer.
pub(crate) type Asking = Mutex<HashMap<String, Instant>>;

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
    /// Its purpose is from the file itself, or from this very content.
    is_known: bool,
}

impl Files {
    /// The map, in at most about `limit` tokens.
    pub fn map(&self, limit: usize) -> Map {
        let entries: Vec<Entry> = self.looked_at.iter().map(|f| f.entry.clone()).collect();
        draw(&entries, self.all, limit)
    }

    /// Takes the purposes that are kept, the oldest first. The same content counts wherever it was.
    /// One of an earlier content is better than none.
    fn take(&mut self, kept: Vec<FilePurpose>) {
        let own: HashMap<(&str, &str), &FilePurpose> = kept
            .iter()
            .map(|p| ((p.path.as_str(), p.content_id.as_str()), p))
            .collect();
        // Later ones take the place of earlier ones.
        let by_content: HashMap<&str, &FilePurpose> =
            kept.iter().map(|p| (p.content_id.as_str(), p)).collect();
        let by_path: HashMap<&str, &FilePurpose> =
            kept.iter().map(|p| (p.path.as_str(), p)).collect();
        for file in self.looked_at.iter_mut().filter(|f| !f.is_known) {
            let (path, id) = (file.entry.file.path.as_str(), file.id.as_str());
            // Two files can have the same content, and a line each.
            let same = own.get(&(path, id)).or_else(|| by_content.get(id));
            file.is_known = same.is_some();
            if let Some(p) = same.or_else(|| by_path.get(path)) {
                file.entry.purpose = one_line(&p.purpose);
            }
        }
    }

    /// The files on the map that somebody should be asked about.
    fn unknown(&self) -> Vec<&LookedAt> {
        let on_map = self.looked_at.iter().take(self.map(MAX_MAP).files);
        let asked = on_map.filter(|f| !f.is_known && !f.entry.declarations.is_empty());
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
    let paths: Vec<String> = committed.iter().map(|f| f.path.clone()).collect();
    let mut ranked = rank(&paths, named, scope);
    let all = ranked.len();
    ranked.truncate(MAX_LOOKED_AT);

    let by_path: HashMap<&str, &CommittedFile> =
        committed.iter().map(|f| (f.path.as_str(), f)).collect();
    let id = |file: &Ranked| by_path.get(file.path.as_str()).map(|f| f.id.clone());
    let ids: Vec<String> = ranked.iter().filter_map(id).collect();
    let texts = vcs.texts(root, &ids, MAX_BYTES).await?;
    // Reading a few hundred files takes a moment, and must not hold up other work.
    let read = tokio::task::spawn_blocking(move || {
        let began = Instant::now();
        let all = ranked.into_iter().zip(ids).zip(texts);
        all.map(|((file, id), text)| {
            let text = text.filter(|_| began.elapsed() < MAX_READING);
            look_at(file, id, &text.unwrap_or_default())
        })
        .collect()
    });
    let looked_at = read.await.unwrap_or_else(|e| {
        tracing::error!(error = %e, "the files of a project could not be read for the map");
        Vec::new()
    });
    Ok(Files { looked_at, all })
}

fn look_at(file: Ranked, id: String, text: &str) -> LookedAt {
    let purpose = own_purpose(&file.path, text);
    LookedAt {
        is_known: purpose.is_some(),
        id,
        entry: Entry {
            declarations: outline(&file.path, text),
            file,
            purpose,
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
    let rules = rules.and_then(|d| d.content).map(|t| mask(&t));
    let architecture = documents.open(DocumentKind::Architecture).await?;
    let architecture = architecture.and_then(|d| d.content).map(|t| mask(&t));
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

/// What research found out: the results of the tasks that this one waits for, also through others, and in short what else
/// there is.
pub(crate) async fn research(
    store: &Store,
    project: &Project,
    task: &Task,
    all: &[Task],
) -> Result<Piece, DocumentError> {
    let needed = all_needed(task, all);
    let found = Documents::new(store, project).research().await?;
    let (mut own, mut others) = (Vec::new(), Vec::new());
    for (open, from) in found {
        let Some(text) = open.content else { continue };
        // A person can have written into it whatever they like.
        let text = mask(&text);
        let (title, short) = in_short(&text);
        let path = open.document.path;
        match from.is_some_and(|id| needed.contains(id.as_str())) {
            true => own.push((path, title, text)),
            false => others.push((path, title, short)),
        }
    }
    // The newest first: what does not fit is the oldest.
    others.reverse();
    Ok(Piece::research(&parts(&own), &parts(&others)))
}

fn parts(all: &[(String, String, String)]) -> Vec<(&str, &str, &str)> {
    all.iter()
        .map(|(path, title, text)| (path.as_str(), title.as_str(), text.as_str()))
        .collect()
}

/// The ids of the tasks that this one waits for, also through others.
fn all_needed<'a>(task: &'a Task, all: &'a [Task]) -> HashSet<&'a str> {
    let mut needed = HashSet::new();
    let mut open: Vec<&str> = task.depends_on.iter().map(String::as_str).collect();
    while let Some(next) = open.pop() {
        if needed.insert(next) {
            let of = all.iter().filter(|t| t.id == next);
            open.extend(of.flat_map(|t| t.depends_on.iter().map(String::as_str)));
        }
    }
    needed
}

/// What was agreed on with linked projects, where the user said that the task touches it.
pub(crate) async fn links(
    store: &Store,
    project: &Project,
    task: &Task,
) -> Result<Piece, StoreError> {
    let mut all = store.list_project_links(&project.workspace_id).await?;
    all.retain(|l| l.tasks.iter().any(|t| t.id == task.id));
    let mut touched = Vec::with_capacity(all.len());
    for link in &all {
        let uses_this = link.from_id == project.id;
        let other = if uses_this {
            &link.to_id
        } else {
            &link.from_id
        };
        let other = store.get_project(other).await?.name;
        let how = seen_from_here(link.kind, uses_this);
        touched.push((format!("{other} {how}: {}", link.title), link.note.as_str()));
    }
    Ok(Piece::links(&touched))
}

/// What linked projects told and no finished task has read, the oldest first. Gives also the ids of those that the task
/// is told: the others wait for the next one.
pub(crate) async fn messages(
    store: &Store,
    project: &Project,
) -> Result<(Piece, Vec<Id>), StoreError> {
    let mut waiting = store.messages_for(&project.id).await?;
    waiting.retain(|m| m.state == MessageState::Waiting);
    let names = names(store, &waiting).await?;
    let (piece, count) = Piece::messages(&words(&names, &waiting));
    let ids = waiting.into_iter().take(count).map(|m| m.id);
    Ok((piece, ids.collect()))
}

/// What linked projects told this very task, also when the user passed it on.
pub(crate) async fn told(store: &Store, task: &Task) -> Result<Piece, StoreError> {
    let mut all = store.messages_for(&task.project_id).await?;
    all.retain(|m| m.readers.iter().any(|t| t.id == task.id));
    let names = names(store, &all).await?;
    Ok(Piece::all_messages(&words(&names, &all)))
}

/// What a session is told of what earlier ones of its task told linked projects. Without it nobody would correct what is
/// not true any more. Empty when there is nothing.
pub(crate) async fn said_before(store: &Store, task_id: &str) -> Result<String, StoreError> {
    let told = store.told_by(task_id).await?;
    let said = told.iter().filter(|t| t.text.is_some()).map(said_to);
    let said: Vec<_> = said.collect();
    if said.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "\n\nThis task has told linked projects this already, and they read it when it is done:\n\n{}\n\nWhen that is \
         not what the finished task does, correct it with tell_project, or take it back with an empty text.",
        said.join("\n\n")
    ))
}

/// What a session is told whose task went back to a checkpoint: it remembers more than linked projects are told now.
/// Empty when it told them nothing.
pub(crate) async fn said_until(store: &Store, task_id: &str) -> Result<String, StoreError> {
    let told = store.told_by(task_id).await?;
    if told.is_empty() {
        return Ok(String::new());
    }
    let said: Vec<_> = told.iter().map(said_to).collect();
    Ok(format!(
        "\n\nWhat you told linked projects went back with the files. Now they are told only this, also when you \
         remember more:\n\n{}\n\nWhen the finished task changes something else for them, tell them again with \
         tell_project.",
        said.join("\n\n")
    ))
}

fn said_to(told: &ToldProject) -> String {
    let project = &told.project;
    match &told.text {
        Some(text) => format!("To {project}:\n{}", quoted(text)),
        None => format!("To {project}: nothing"),
    }
}

/// The name of the project of each message.
async fn names(store: &Store, all: &[ProjectMessage]) -> Result<Vec<String>, StoreError> {
    let mut names = Vec::with_capacity(all.len());
    for message in all {
        names.push(store.get_project(&message.from.project_id).await?.name);
    }
    Ok(names)
}

/// For each message the project, the key of its task and the words.
fn words<'a>(names: &'a [String], all: &'a [ProjectMessage]) -> Vec<(&'a str, &'a str, &'a str)> {
    let all = names.iter().zip(all);
    all.map(|(name, m)| (name.as_str(), m.from.key.as_str(), m.text.as_str()))
        .collect()
}

/// Draws the maps of tasks. Clones share the lock.
pub(crate) struct Mapper<'a, R, V> {
    pub planner: &'a Planner<R>,
    pub vcs: &'a V,
    pub asking: &'a Asking,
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
        // A map only helps: the work goes on without one.
        let mut files = self.stop.or(look).await?.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the files of a project could not be read for the map");
            Files::default()
        });
        let store = self.planner.store();

        let mut asking = self.stop.or(self.asking.lock()).await?;
        files.take(store.file_purposes(&project.id).await?);
        let unknown = files.unknown();
        let in_vain = asking.get(&project.id);
        let is_open = in_vain.is_none_or(|at| at.elapsed() >= PAUSE);
        if is_open && unknown.len() >= MIN_ASKED {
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
                Ok(answer) => match purposes(&unknown, &answer) {
                    Some(purposes) => {
                        store.keep_file_purposes(&project.id, &purposes).await?;
                        files.take(purposes);
                    }
                    None => {
                        asking.insert(project.id.clone(), Instant::now());
                        tracing::warn!("an answer had none of the files that were asked about");
                    }
                },
                // The budget stops the work itself too. It says nothing about the question.
                Err(PlanningError::Budget(_)) => {}
                // What is wrong will also stop the work itself, and is told then.
                Err(e) => {
                    asking.insert(project.id.clone(), Instant::now());
                    tracing::warn!(error = %e, "nobody could say what the files are for");
                }
            }
        }
        Ok(Piece::map(&files.map(MAX_MAP), files.all))
    }
}

/// The files with what they declare, as text for the prompt. Never what is in them: a value could be a
/// password.
fn question(files: &[&LookedAt]) -> String {
    let one = |f: &&LookedAt| {
        let mut declared = String::new();
        for d in &f.entry.declarations {
            let line = format!("{}{}\n", "  ".repeat(d.depth), d.signature);
            if declared.len() + line.len() > MAX_DECLARED {
                break;
            }
            declared.push_str(&line);
        }
        let path = &f.entry.file.path;
        format!("<file path=\"{path}\">\n{declared}</file>")
    };
    files.iter().map(one).collect::<Vec<_>>().join("\n")
}

/// What was answered about each file that was asked for, or `None` when that is nothing. A file that
/// was left out keeps its old line, and is not asked for again until it changes.
fn purposes(asked: &[&LookedAt], answer: &PurposesAnswer) -> Option<Vec<FilePurpose>> {
    let said = |path: &str| {
        let mut all = answer.files.iter();
        let found = all.find(|a| a.path.trim_start_matches("./") == path);
        found.and_then(|a| one_line(&a.purpose))
    };
    if !asked.iter().any(|f| said(&f.entry.file.path).is_some()) {
        return None;
    }
    let one = |f: &&LookedAt| FilePurpose {
        path: f.entry.file.path.clone(),
        content_id: f.id.clone(),
        purpose: said(&f.entry.file.path)
            .or_else(|| f.entry.purpose.clone())
            .unwrap_or_default(),
    };
    Some(asked.iter().map(one).collect())
}
