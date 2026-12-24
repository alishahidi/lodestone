//! Going back to a checkpoint of a task, and how the task goes on from there.

use std::path::Path;
use std::time::Duration;

use lodestone_context::packet::{packet, Piece};
use lodestone_domain::packet::Packet;
use lodestone_domain::{
    Checkpoint, CheckpointKind, GoBack, Run, RunKind, Task, TaskMessage, TaskStatus, Timestamp,
};
use lodestone_git::{Change, ChangeKind, Vcs, Worktree};
use lodestone_planner::run::PlanningError;
use lodestone_store::{now_ms, NewCheckpoint, Store, StoreError, TaskReturn};

use crate::by_hand::hold;
use crate::context::{said_before, said_until};
use crate::decide::open_folder;
use crate::run::TaskError;
use crate::schedule::{Desk, Scheduler, MAX_FEEDBACK};

/// What a session is told that goes on. Messages of the user come after it.
const GO_ON: &str = "Go on with the task where you stopped, and finish it as you were told at the \
    beginning. When the user says something more, that counts too. End with the summary of the whole task.";

/// How a session is told that its files are older than it remembers. The words were tried with the
/// real Claude Code: it does not notice this by itself.
const FILES_ARE_BACK: &str = "The files of this task were put back to how they were at an earlier \
    point of this session. What was changed after that point is gone from disk, also where you \
    remember it as done:";
const READ_AGAIN: &str = "Read these files again before you change anything. What they contain now \
    counts, not what you remember. Do not redo the lost changes just because you had made them: make \
    a change only when the task still needs it.";
/// Most files that are named one by one.
const MAX_NAMED: usize = 20;

/// Why a session is ended whose files go back.
const GOING_BACK: &str = "Its files go back to a checkpoint.";
const BACK: &str = "Its files are back at a checkpoint.";
const FORKED: &str = "It goes on from a checkpoint, without what came after.";
const RETRIED: &str = "It starts again from the files of a checkpoint.";

const NOT_THERE: &str = "This checkpoint is not there any more.";

/// Longer than a session needs to end, and to keep its last checkpoint.
const END_LIMIT: Duration = Duration::from_secs(60);

/// How Claude Code says that it cannot go on with a session there: the place or the session is not
/// known, or it does not have the option any more.
const CANNOT_GO_ON: [&str; 3] = [
    "No message found with message.uuid",
    "No conversation found",
    "unknown option",
];

/// A session of Claude Code that a new run goes on with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Resume {
    pub(crate) session: String,
    /// Goes on with a copy that ends after this line. Without it, with the session itself.
    pub(crate) from: Option<Place>,
}

/// A line in the conversation of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) message: String,
    /// What the user said since then is not in the copy.
    pub(crate) at: Timestamp,
}

impl Resume {
    /// True when the session has read this message. A new one has read none, so it is told all.
    pub(crate) fn knows(&self, message: &TaskMessage) -> bool {
        let Some(heard_at) = message.heard_at else {
            return false;
        };
        self.from.as_ref().is_none_or(|place| heard_at < place.at)
    }
}

/// How a session begins.
#[derive(Debug, Clone)]
pub(crate) struct Opening {
    pub(crate) told: Packet,
    pub(crate) resume: Option<Resume>,
    /// What a new session is told when this one cannot go on.
    pub(crate) otherwise: Option<Packet>,
}

impl Opening {
    /// A new session.
    pub(crate) fn new(told: Packet) -> Self {
        Self {
            told,
            resume: None,
            otherwise: None,
        }
    }

    /// The same session goes on.
    pub(crate) fn going_on(session: String) -> Self {
        Self {
            told: packet(GO_ON.to_owned(), &[]),
            resume: Some(Resume {
                session,
                from: None,
            }),
            otherwise: None,
        }
    }
}

/// True when a session could not go on where it should, and never began.
pub(crate) fn cannot_go_on_there(error: &TaskError) -> bool {
    let TaskError::Run(PlanningError::Run { message, .. }) = error else {
        return false;
    };
    CANNOT_GO_ON.iter().any(|said| message.contains(said))
}

/// How a task goes on after its files went back. `prompt` and `pieces` are what a new session of the
/// task is told.
pub(crate) async fn opening(
    store: &Store,
    vcs: &impl Vcs,
    tree: &Worktree,
    back: &TaskReturn,
    prompt: &str,
    pieces: &[Piece],
) -> Result<Opening, TaskError> {
    let all = store.list_checkpoints(&back.task_id).await?;
    let at = all.iter().position(|c| c.id == back.checkpoint_id);
    // It goes with its checkpoint, so there is one.
    let Some(at) = at else {
        return Ok(Opening::new(packet(prompt.to_owned(), pieces)));
    };
    let there = &all[at];
    let work = vcs.compare(tree, &tree.base, &there.commit_sha).await?;
    let text = if work.is_empty() {
        prompt.to_owned()
    } else {
        already_begun(prompt, &tree.base)
    };
    let afresh = packet(text + &said_before(store, &back.task_id).await?, pieces);
    let (text, resume) = match back.how {
        GoBack::Retry => return Ok(Opening::new(afresh)),
        GoBack::Files => {
            let Some(session) = last_session(store, &back.task_id).await? else {
                return Ok(Opening::new(afresh));
            };
            let changes = vcs.compare(tree, &back.known_sha, &there.commit_sha);
            let from = None;
            let text = files_are_back(&changes.await?) + &said_until(store, &back.task_id).await?;
            (text, Resume { session, from })
        }
        GoBack::Fork => {
            let Some(resume) = copy_until(store, &all[..=at]).await? else {
                return Ok(Opening::new(afresh));
            };
            // Its files may have gone back after that line, and it remembers them as they were then.
            let changes = match remembered(&all[..=at]) {
                Some(step) => {
                    let changes = vcs.compare(tree, &step.commit_sha, &there.commit_sha);
                    changes.await?
                }
                None => Vec::new(),
            };
            let text = match changes.is_empty() {
                true => look_first(&tree.base),
                false => files_are_back(&changes),
            };
            (text, resume)
        }
    };
    Ok(Opening {
        told: packet(text, &[]),
        resume: Some(resume),
        otherwise: Some(afresh),
    })
}

/// The session that worked on the task last.
pub(crate) async fn last_session(
    store: &Store,
    task_id: &str,
) -> Result<Option<String>, StoreError> {
    let runs = store.list_task_runs(task_id).await?;
    let mut work = runs.into_iter().filter(|r| r.kind == RunKind::Execute);
    Ok(work.find_map(|r| r.session_id))
}

/// The step that ended at the same line as the last of these checkpoints. Its files are those that the
/// session remembers there. `None` when it had said nothing yet.
fn remembered(until: &[Checkpoint]) -> Option<&Checkpoint> {
    let there = until.last().filter(|c| c.message.is_some())?;
    let mut steps = until.iter().rev().filter(|c| c.call.is_some());
    steps.find(|c| c.message == there.message)
}

/// The session of the last of these checkpoints, until there. `None` when it had said nothing yet.
async fn copy_until(store: &Store, until: &[Checkpoint]) -> Result<Option<Resume>, StoreError> {
    let Some(there) = until.last() else {
        return Ok(None);
    };
    let run = store.get_run(&there.run_id).await?;
    let (Some(session), Some(message)) = (run.session_id, there.message.clone()) else {
        return Ok(None);
    };
    // Only the time of a step is the time of its line. Other checkpoints are later than that.
    let at = remembered(until).map_or(run.started_at, |c| c.created_at);
    let from = Some(Place { message, at });
    Ok(Some(Resume { session, from }))
}

/// What a new session is told that starts with files of an earlier one.
pub(crate) fn already_begun(prompt: &str, base: &str) -> String {
    format!(
        "{prompt}\n\nAn earlier session has begun this task already, and its work is in the folder. Do \
         not start again from nothing: look at what is there, for example with `git diff {base}`, and \
         finish it."
    )
}

fn look_first(base: &str) -> String {
    format!(
        "The files of this task are as they were at this point of the session. They may hold more than \
         you remember: look at them first, for example with `git diff {base}`.\n\n{GO_ON}"
    )
}

/// Tells a session how its files differ from what it remembers.
fn files_are_back(changes: &[Change]) -> String {
    if changes.is_empty() {
        return GO_ON.to_owned();
    }
    let line = |c: &Change| {
        let what = match c.kind {
            ChangeKind::Modified => "back to an earlier state",
            ChangeKind::Deleted => "gone, it did not exist yet",
            ChangeKind::Added => "there now, also when you remember it as gone or do not know it",
        };
        format!("- {}: {what}", c.path)
    };
    let mut lines: Vec<String> = changes.iter().take(MAX_NAMED).map(line).collect();
    if changes.len() > MAX_NAMED {
        lines.push(format!("- and {} more", changes.len() - MAX_NAMED));
    }
    let lines = lines.join("\n");
    format!("{FILES_ARE_BACK}\n{lines}\n\n{READ_AGAIN}\n\n{GO_ON}")
}

/// Puts the files of a task where it goes back to. It can be done again when something came in
/// between. Gives the folder with its base.
pub(crate) async fn files_back(
    store: &Store,
    vcs: &impl Vcs,
    tree: &Worktree,
    back: &TaskReturn,
) -> Result<Worktree, TaskError> {
    let all = store.list_checkpoints(&back.task_id).await?;
    let there = all.iter().find(|c| c.id == back.checkpoint_id);
    let Some(there) = there else {
        return refuse(NOT_THERE);
    };
    Ok(vcs.go_to(tree, &back.from_sha, &there.commit_sha).await?)
}

/// Puts the files of a task back, and gives it the status for that. See [`files_back`].
pub(crate) async fn put_back(
    store: &Store,
    vcs: &impl Vcs,
    tree: &Worktree,
    back: &TaskReturn,
) -> Result<(), TaskError> {
    files_back(store, vcs, tree, back).await?;
    store.set_task_result(&back.task_id, None, None).await?;
    let (to, reason) = match back.how {
        GoBack::Files => (TaskStatus::Paused, BACK),
        GoBack::Fork => (TaskStatus::Ready, FORKED),
        GoBack::Retry => (TaskStatus::Ready, RETRIED),
    };
    if to == TaskStatus::Ready {
        store.reset_task_attempts(&back.task_id).await?;
    }
    store
        .set_task_status(&back.task_id, to, Some(reason))
        .await?;
    Ok(store.files_are_back(&back.task_id).await?)
}

fn refuse<T>(why: impl Into<String>) -> Result<T, TaskError> {
    Err(TaskError::NotReady(why.into()))
}

/// The new description of a task, when the user changed it.
fn new_words<'a>(
    task: &Task,
    how: GoBack,
    prompt: Option<&'a str>,
) -> Result<Option<&'a str>, TaskError> {
    let prompt = prompt.map(str::trim).filter(|_| how == GoBack::Retry);
    let Some(words) = prompt.filter(|words| *words != task.description.trim()) else {
        return Ok(None);
    };
    if words.is_empty() {
        return refuse("Say what the task is.");
    }
    if words.chars().count() > MAX_FEEDBACK {
        return refuse(format!("Use at most {MAX_FEEDBACK} characters."));
    }
    Ok(Some(words))
}

/// Where a task goes back to.
struct Wish<'a> {
    checkpoint_id: &'a str,
    how: GoBack,
    /// Its new description.
    words: Option<&'a str>,
}

impl Scheduler {
    /// Puts the files of a task back to one of its checkpoints, and says how it goes on from there. A
    /// session that works on it is ended first. How the files are now is kept as a checkpoint too.
    pub async fn go_back(
        &self,
        vcs: &impl Vcs,
        data_dir: &Path,
        task_id: &str,
        checkpoint_id: &str,
        how: GoBack,
        prompt: Option<&str>,
    ) -> Result<Task, TaskError> {
        use TaskStatus::{Failed, InProgress, NeedsHuman, Paused, Verifying};
        let mut desk = self.desk.lock().await;
        let mut task = self.store.get_task(task_id).await?;
        if desk.goes_back(task_id) {
            return refuse(format!("{} goes back to a checkpoint already.", task.key));
        }
        let fine = |t: &Task| matches!(t.status, Paused | NeedsHuman | Failed);
        if !fine(&task) && !matches!(task.status, InProgress | Verifying) {
            let why = format!("{} cannot go back: it is {}.", task.key, task.status);
            return refuse(why);
        }
        let back = Wish {
            checkpoint_id,
            how,
            words: new_words(&task, how, prompt)?,
        };
        self.place(&task, checkpoint_id).await?;
        let works = desk.stop_of(task_id).is_some();
        if works {
            desk.end_to_go_back(task_id, GOING_BACK);
            drop(desk);
            let ended = self
                .wait_until(END_LIMIT, |desk| desk.stop_of(task_id).is_none())
                .await;
            desk = self.desk.lock().await;
            desk.has_ended(task_id);
            if !ended {
                return refuse("The session does not end. Try again in a moment.");
            }
        }
        let _hold = hold(data_dir, &task)?;
        task = self.store.get_task(task_id).await?;
        if !fine(&task) {
            // It was finished in the last moment, for example.
            let (key, status) = (&task.key, task.status);
            return refuse(format!("{key} cannot go back any more: it is {status}."));
        }
        let done = self.go_there(&desk, vcs, data_dir, &task, &back).await;
        if let Err(e) = &done {
            self.note_trouble(&task, works, e).await;
        }
        done?;
        Ok(self.store.get_task(task_id).await?)
    }

    /// Does it, now that nobody works on the task.
    async fn go_there(
        &self,
        desk: &Desk,
        vcs: &impl Vcs,
        data_dir: &Path,
        task: &Task,
        wish: &Wish<'_>,
    ) -> Result<(), TaskError> {
        let project = self.store.get_project(&task.project_id).await?;
        let before = self.store.list_tasks(&project.id).await?;
        let Some(tree) = open_folder(vcs, data_dir, &project, task).await? else {
            let key = &task.key;
            return refuse(format!("{key} has no folder with its work any more."));
        };
        let from_sha = self.keep_what_is_there(vcs, &tree, task).await?;
        let known_sha = match self.store.get_return(&task.id).await? {
            Some(back) => self.still_known(&back).await?,
            None => from_sha.clone(),
        };
        // It fails when git does not have the files any more. Then nothing may change.
        let there = self.place(task, wish.checkpoint_id).await?;
        vcs.compare(&tree, &from_sha, &there.commit_sha).await?;
        let back = TaskReturn {
            task_id: task.id.clone(),
            checkpoint_id: wish.checkpoint_id.to_owned(),
            how: wish.how,
            known_sha,
            from_sha,
            created_at: now_ms(),
            put_back: false,
        };
        self.store.begin_return(&back, wish.words).await?;
        put_back(&self.store, vcs, &tree, &back).await?;
        self.settle(desk, &project.id, &before).await?;
        desk.wake(&project.id);
        Ok(())
    }

    /// A checkpoint of the task.
    async fn place(&self, task: &Task, checkpoint_id: &str) -> Result<Checkpoint, TaskError> {
        let all = self.store.list_checkpoints(&task.id).await?;
        let there = all.into_iter().find(|c| c.id == checkpoint_id);
        there.map_or_else(|| refuse(NOT_THERE), Ok)
    }

    /// Says on the task why its files are not where the user wanted them.
    async fn note_trouble(&self, task: &Task, ended: bool, trouble: &TaskError) {
        let noted = async {
            let back = self.store.get_return(&task.id).await?;
            let why = if back.is_some_and(|b| !b.put_back) {
                format!("Its files could not all be put back. Go back once more. {trouble}")
            } else if ended {
                format!("Its session was ended, but its files did not go back. {trouble}")
            } else {
                // Nothing has changed.
                return Ok(());
            };
            let to = TaskStatus::NeedsHuman;
            self.store.set_task_status(&task.id, to, Some(&why)).await?;
            Ok::<(), StoreError>(())
        };
        if let Err(e) = noted.await {
            tracing::warn!(error = %e, "a task does not say that its files are not back");
        }
    }

    /// The files as the last session knows them, when the task did not go on since this way back.
    async fn still_known(&self, back: &TaskReturn) -> Result<String, StoreError> {
        let runs = self.store.list_task_runs(&back.task_id).await?;
        let mut work = runs.into_iter().filter(|r| r.kind == RunKind::Execute);
        let last = work.find(|r| r.session_id.is_some());
        // A new session, or a copy, has been there without a step. It knows only where it began.
        let began = |r: &Run| back.how != GoBack::Files && r.started_at >= back.created_at;
        if let Some(run) = last.filter(began) {
            let all = self.store.list_checkpoints(&back.task_id).await?;
            let start = |c: &Checkpoint| c.run_id == run.id && c.kind == CheckpointKind::Start;
            if let Some(at) = all.iter().position(start) {
                let known = remembered(&all[..=at]).unwrap_or(&all[at]);
                return Ok(known.commit_sha.clone());
            }
        }
        Ok(back.known_sha.clone())
    }

    /// Keeps the files as they are now as a checkpoint, and gives the snapshot that has them.
    async fn keep_what_is_there(
        &self,
        vcs: &impl Vcs,
        tree: &Worktree,
        task: &Task,
    ) -> Result<String, TaskError> {
        let all = self.store.list_checkpoints(&task.id).await?;
        let Some(newest) = all.last() else {
            return refuse(NOT_THERE);
        };
        let now = vcs.snapshot(tree, Some(&newest.commit_sha)).await?;
        if let Some(back) = self.store.get_return(&task.id).await? {
            // It did not go on since it went back. Then only what somebody changed by hand is new.
            let there = all.iter().find(|c| c.id == back.checkpoint_id);
            let there = there.map_or(back.from_sha.as_str(), |c| &c.commit_sha);
            if vcs.compare(tree, there, &now.commit).await?.is_empty() {
                // Not the new snapshot: what was ignored there comes back only with that one.
                return Ok(there.to_owned());
            }
        }
        let new = NewCheckpoint {
            task_id: task.id.clone(),
            run_id: newest.run_id.clone(),
            kind: CheckpointKind::Before,
            attempt: newest.attempt,
            commit_sha: now.commit.clone(),
            call: None,
            message: newest.message.clone(),
            files: now.files,
            created_at: now_ms(),
        };
        self.store.add_checkpoint(&new).await?;
        Ok(now.commit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_told_each_change_in_words_and_not_hundreds_of_them() {
        let change = |path: String, kind| Change {
            path,
            kind,
            is_repository: false,
        };
        assert_eq!(files_are_back(&[]), GO_ON);
        let mut changes = vec![
            change("a.py".into(), ChangeKind::Added),
            change("b.py".into(), ChangeKind::Deleted),
        ];
        let told = files_are_back(&changes);
        assert!(told.contains(
            "\n- a.py: there now, also when you remember it as gone or do not know it\n"
        ));
        assert!(told.contains("\n- b.py: gone, it did not exist yet\n"));
        assert!(told.ends_with(GO_ON) && !told.contains("more\n"));

        let many = (0..20).map(|n| change(format!("{n}.md"), ChangeKind::Modified));
        changes.extend(many);
        let told = files_are_back(&changes);
        assert!(told.contains("\n- 17.md: back to an earlier state\n- and 2 more\n"));
        assert!(!told.contains("18.md"));
    }
}
