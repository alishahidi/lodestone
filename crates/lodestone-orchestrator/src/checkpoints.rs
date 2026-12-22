//! Keeps what the files of a task were after each step of its session that changed them, so that the
//! user can go back there. The session never waits for this, and never fails because of it.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use lodestone_domain::{Checkpoint, CheckpointKind, Id, Task, TaskStatus, Timestamp};
use lodestone_git::{GitError, Snapshot, Vcs, Worktree};
use lodestone_runner::stream::StreamEvent;
use lodestone_store::{now_ms, NewCheckpoint, Store, StoreError};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::circles::{note, Round};
use crate::decide::{open_folder, work_in_folder};
use crate::goback::Resume;
use crate::run::{waits_for_review, TaskError};
use crate::steer::is_resumed;

/// The tools after which the files are looked at. A failed one may have changed some too.
const CHANGE_FILES: [&str; 5] = ["Edit", "MultiEdit", "Write", "NotebookEdit", "Bash"];

/// How long the files may take. The end of a session waits for the last ones, but not for ever.
const PATIENCE: Duration = Duration::from_secs(30);

/// The checkpoints of a task that the user can go back to, the oldest first. None, when it has no
/// folder with work in it: they are in there.
pub async fn checkpoints_of(
    store: &Store,
    vcs: &impl Vcs,
    data_dir: &Path,
    task: &Task,
) -> Result<Vec<Checkpoint>, TaskError> {
    let project = store.get_project(&task.project_id).await?;
    let back = store.get_return(&task.id).await?.is_some();
    let goes_on = back || is_resumed(task) || waits_for_review(task);
    let tree = if goes_on && task.status == TaskStatus::Ready {
        open_folder(vcs, data_dir, &project, task).await?
    } else {
        work_in_folder(vcs, data_dir, &project, task).await?
    };
    if tree.is_none() {
        return Ok(Vec::new());
    }
    Ok(store.list_checkpoints(&task.id).await?)
}

/// A step that ended and may have changed files.
#[derive(Debug, PartialEq, Eq)]
struct Step {
    call: String,
    message: Option<String>,
    at: Timestamp,
}

/// What a session tells about itself.
#[derive(Debug, PartialEq, Eq)]
enum Told {
    /// It runs, so its run is in the database.
    Started,
    /// A tool that may change files begins.
    Busy,
    /// One has ended.
    Step(Step),
    /// None runs any more.
    Quiet,
    /// The same error came back too often.
    Circles(Round),
}

/// Hears everything a session does, in order, and tells about the steps that count here.
#[derive(Debug)]
pub(crate) struct Listener {
    /// The calls that may change files and have no result yet, each with the subagent it is from.
    open: HashMap<String, Option<String>>,
    message: Option<String>,
    /// When each failed call has ended.
    failed: HashMap<String, Timestamp>,
    tell: UnboundedSender<Told>,
}

impl Listener {
    /// The session has started.
    pub(crate) fn started(&self) {
        self.say(Told::Started);
    }

    /// The session did something.
    pub(crate) fn hear(&mut self, event: &StreamEvent) {
        match event {
            StreamEvent::ToolUse {
                id,
                name,
                parent_tool_use_id,
                ..
            } if CHANGE_FILES.contains(&name.as_str()) => {
                self.open.insert(id.clone(), parent_tool_use_id.clone());
                self.say(Told::Busy);
            }
            StreamEvent::ToolResult {
                tool_use_id,
                parent_tool_use_id,
                uuid,
                is_error,
                ..
            } => {
                // The session can go on only from a line of its own, not from one of a subagent.
                if parent_tool_use_id.is_none() && uuid.is_some() {
                    self.message.clone_from(uuid);
                }
                if *is_error {
                    self.failed.insert(tool_use_id.clone(), now_ms());
                }
                self.ends(tool_use_id);
            }
            _ => {}
        }
    }

    /// The session is stopped, because the same error came back too often.
    pub(crate) fn circles(&self, error: String, count: u32, first_call: String) {
        let since = self.failed.get(&first_call).copied();
        self.say(Told::Circles(Round {
            error,
            count,
            since: since.unwrap_or_else(now_ms),
            first_call,
        }));
    }

    fn ends(&mut self, call: &str) {
        let before = self.open.len();
        if self.open.remove(call).is_some() {
            self.say(Told::Step(Step {
                call: call.to_owned(),
                message: self.message.clone(),
                at: now_ms(),
            }));
        }
        // A subagent that was ended in the middle of a step gives no result for it.
        self.open.retain(|_, from| from.as_deref() != Some(call));
        if self.open.is_empty() && before > 0 {
            self.say(Told::Quiet);
        }
    }

    fn say(&self, told: Told) {
        // Nobody listens any more when the run was not found.
        let _ = self.tell.send(told);
    }
}

/// Why a checkpoint is missing. Only the log says it.
#[derive(Debug, thiserror::Error)]
enum Missing {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("the files took too long")]
    Slow,
    #[error("the run of the session is not in the database")]
    NoRun,
}

/// Takes the checkpoints of one session.
#[derive(Debug)]
pub(crate) struct Keeper<'a, V> {
    store: &'a Store,
    vcs: &'a V,
    tree: &'a Worktree,
    task: &'a Task,
    /// The commit of the newest checkpoint.
    last: Option<String>,
    /// Where the session stands before it goes on.
    message: Option<String>,
    /// The files at its beginning, until its run is known.
    start: Option<(Snapshot, Timestamp)>,
}

impl<'a, V: Vcs> Keeper<'a, V> {
    /// Takes the files as they are before a session begins. When the last one goes on, that gets a
    /// checkpoint only when the files are not those of the newest one any more.
    pub(crate) async fn begin(
        store: &'a Store,
        vcs: &'a V,
        tree: &'a Worktree,
        task: &'a Task,
        resume: Option<&Resume>,
    ) -> Self {
        let mut keeper = Self {
            store,
            vcs,
            tree,
            task,
            last: None,
            message: None,
            start: None,
        };
        if let Err(e) = keeper.look_at_start(resume).await {
            keeper.warn(&e);
        }
        keeper
    }

    async fn look_at_start(&mut self, resume: Option<&Resume>) -> Result<(), Missing> {
        if let Some(newest) = self.store.list_checkpoints(&self.task.id).await?.pop() {
            self.last = Some(newest.commit_sha);
            self.message = newest.message;
        }
        let copied = resume.and_then(|r| r.from.as_ref());
        if resume.is_none() || copied.is_some() {
            // The lines of a copy have the same names as before.
            self.message = copied.map(|place| place.message.clone());
        }
        let at = now_ms();
        let taken = self.files().await?;
        if resume.is_none() || copied.is_some() || self.last.is_none() || !taken.files.is_empty() {
            self.last = Some(taken.commit.clone());
            self.start = Some((taken, at));
        }
        Ok(())
    }

    /// The ear for the session, and what [`Keeper::keep`] needs to follow it.
    pub(crate) fn listen(&self) -> (Listener, Ended) {
        let (tell, told) = unbounded_channel();
        let listener = Listener {
            open: HashMap::new(),
            message: self.message.clone(),
            failed: HashMap::new(),
            tell,
        };
        (listener, Ended(told))
    }

    /// Takes a checkpoint after each step that changed files, until the listener is gone and the last
    /// change is kept too. `log` is the log of the session's run.
    ///
    /// The files are those after a step only while no tool runs that may change them. When one begins
    /// before they are taken, that waits for the next quiet moment.
    pub(crate) async fn keep(mut self, Ended(mut told): Ended, log: String) {
        // Without it no session began.
        let Some(Told::Started) = told.recv().await else {
            return;
        };
        let run = match self.run_with(&log).await {
            Ok(run) => run,
            Err(e) => return self.warn(&e),
        };
        if let Err(e) = self.note_start(&run).await {
            self.warn(&e);
        }
        let mut newest: Option<Step> = None;
        // Whether a tool ran that may have changed files, one runs now, and the files were not taken
        // since.
        let (mut worked, mut busy, mut due) = (false, false, false);
        let mut round = None;
        loop {
            tokio::select! {
                // What the session tells comes first, and drops the files that are not taken yet.
                biased;
                next = told.recv() => match next {
                    Some(Told::Started) => {}
                    Some(Told::Busy) => (worked, busy) = (true, true),
                    Some(Told::Quiet) => (busy, due) = (false, true),
                    Some(Told::Step(step)) => newest = Some(step),
                    Some(Told::Circles(circles)) => round = Some(circles),
                    None => break,
                },
                taken = self.files(), if due && !busy => {
                    due = false;
                    self.after(newest.as_ref(), taken, &run).await;
                }
            }
        }
        // The session is gone. It may have been ended in the middle of a tool.
        if worked {
            let taken = self.files().await;
            self.after(newest.as_ref(), taken, &run).await;
        }
        if let Some(round) = round {
            if let Err(e) = note(self.store, self.task, &run, round).await {
                tracing::warn!(task = self.task.key, error = %e, "circles were not noted");
            }
        }
    }

    fn warn(&self, why: &Missing) {
        tracing::warn!(task = self.task.key, error = %why, "a checkpoint is missing");
    }

    /// Finds the run of the session. Each has a log of its own.
    async fn run_with(&self, log: &str) -> Result<Id, Missing> {
        let runs = self.store.list_task_runs(&self.task.id).await?;
        let own = runs
            .into_iter()
            .find(|r| r.log_path.as_deref() == Some(log));
        Ok(own.ok_or(Missing::NoRun)?.id)
    }

    /// Notes how the files were when the session began.
    async fn note_start(&mut self, run: &str) -> Result<(), Missing> {
        if let Some((taken, at)) = self.start.take() {
            let new = NewCheckpoint {
                message: self.message.clone(),
                ..self.checkpoint(CheckpointKind::Start, run, taken, at)
            };
            self.store.add_checkpoint(&new).await?;
        }
        Ok(())
    }

    /// Keeps the files after a step, when they changed. Before the first one has ended there is none.
    async fn after(&mut self, step: Option<&Step>, taken: Result<Snapshot, Missing>, run: &str) {
        let kept = match taken {
            Ok(taken) if taken.files.is_empty() => return,
            Ok(taken) => self.add(step, taken, run).await,
            Err(e) => Err(e),
        };
        if let Err(e) = kept {
            self.warn(&e);
        }
    }

    async fn add(
        &mut self,
        step: Option<&Step>,
        taken: Snapshot,
        run: &str,
    ) -> Result<(), Missing> {
        let commit = taken.commit.clone();
        let at = step.map_or_else(now_ms, |s| s.at);
        let message = step.map_or(&self.message, |s| &s.message);
        let new = NewCheckpoint {
            call: step.map(|s| s.call.clone()),
            message: message.clone(),
            ..self.checkpoint(CheckpointKind::Edit, run, taken, at)
        };
        self.store.add_checkpoint(&new).await?;
        self.last = Some(commit);
        Ok(())
    }

    async fn files(&self) -> Result<Snapshot, Missing> {
        let taken = self.vcs.snapshot(self.tree, self.last.as_deref());
        let taken = tokio::time::timeout(PATIENCE, taken).await;
        Ok(taken.map_err(|_| Missing::Slow)??)
    }

    fn checkpoint(
        &self,
        kind: CheckpointKind,
        run: &str,
        taken: Snapshot,
        at: Timestamp,
    ) -> NewCheckpoint {
        NewCheckpoint {
            task_id: self.task.id.clone(),
            run_id: run.to_owned(),
            kind,
            attempt: self.task.attempts + 1,
            commit_sha: taken.commit,
            call: None,
            message: None,
            files: taken.files,
            created_at: at,
        }
    }
}

/// The steps of a session that ended and that nobody looked at yet.
#[derive(Debug)]
pub(crate) struct Ended(UnboundedReceiver<Told>);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn call(id: &str, name: &str) -> StreamEvent {
        StreamEvent::ToolUse {
            message_id: None,
            id: id.into(),
            name: name.into(),
            input: Value::Null,
            parent_tool_use_id: None,
        }
    }

    fn result(id: &str, uuid: Option<&str>, parent: Option<&str>) -> StreamEvent {
        StreamEvent::ToolResult {
            tool_use_id: id.into(),
            is_error: id == "failed",
            content: String::new(),
            parent_tool_use_id: parent.map(Into::into),
            uuid: uuid.map(Into::into),
        }
    }

    /// Everything that is told.
    fn told(events: &[StreamEvent]) -> Vec<Told> {
        let (tell, mut told) = unbounded_channel();
        let mut listener = Listener {
            open: HashMap::new(),
            failed: HashMap::new(),
            message: Some("before".into()),
            tell,
        };
        events.iter().for_each(|e| listener.hear(e));
        std::iter::from_fn(|| told.try_recv().ok()).collect()
    }

    /// The call and the place in the conversation of each step that counts.
    fn heard(events: &[StreamEvent]) -> Vec<(String, Option<String>)> {
        let steps = told(events).into_iter().filter_map(|told| match told {
            Told::Step(step) => Some((step.call, step.message)),
            _ => None,
        });
        steps.collect()
    }

    #[test]
    fn only_tools_that_can_change_files_count_also_when_they_fail() {
        let steps = heard(&[
            call("read", "Read"),
            result("read", Some("1"), None),
            call("edit", "Edit"),
            result("edit", Some("2"), None),
            call("failed", "Bash"),
            result("failed", Some("3"), None),
            result("unknown", Some("4"), None),
        ]);
        let expected = [("edit", "2"), ("failed", "3")];
        assert_eq!(
            steps,
            expected.map(|(c, m)| (c.to_owned(), Some(m.to_owned())))
        );
    }

    #[test]
    fn a_step_of_a_subagent_stands_at_the_last_line_of_the_session_itself() {
        let steps = heard(&[
            call("first", "Write"),
            result("first", None, Some("agent")),
            call("look", "Glob"),
            result("look", Some("main"), None),
            call("agent", "Task"),
            call("inner", "Write"),
            result("inner", Some("sub"), Some("agent")),
            result("agent", Some("after"), None),
            call("last", "Bash"),
            result("last", None, None),
        ]);
        let expected = [("first", "before"), ("inner", "main"), ("last", "after")];
        assert_eq!(
            steps,
            expected.map(|(c, m)| (c.to_owned(), Some(m.to_owned())))
        );
    }

    #[test]
    fn it_is_quiet_when_no_tool_runs_that_may_change_files() {
        let words = |events: &[StreamEvent]| -> String {
            let told = told(events);
            let word = |t: &Told| match t {
                Told::Busy => 'b',
                Told::Step(_) => 's',
                Told::Quiet => 'q',
                Told::Started | Told::Circles(_) => '?',
            };
            told.iter().map(word).collect()
        };
        let two = [call("a", "Edit"), call("b", "Bash")];
        let ends = [result("b", None, None), result("a", None, None)];
        assert_eq!(words(&[&two[..], &ends[..]].concat()), "bbssq");
        // Reading never makes it busy.
        let read = [call("r", "Read"), result("r", None, None)];
        assert_eq!(words(&read), "");
        // A subagent was ended while its tool ran.
        let mut inner = call("inner", "Bash");
        if let StreamEvent::ToolUse {
            parent_tool_use_id, ..
        } = &mut inner
        {
            *parent_tool_use_id = Some("agent".into());
        }
        let agent = [call("agent", "Agent"), inner, result("agent", None, None)];
        assert_eq!(words(&agent), "bq");
    }
}
