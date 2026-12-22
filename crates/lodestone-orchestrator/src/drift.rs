//! Notices when a session does not work on its task any more.
//!
//! A look at the paths of its changes costs nothing. Only when none of its last steps changed a file of
//! the task, a small model is asked what they are about.

use std::path::{Path, PathBuf};

use lodestone_context::secrets::mask;
use lodestone_domain::scope::Scope;
use lodestone_domain::{Project, Task};
use lodestone_guard::advise;
use lodestone_planner::run::Planner;
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::{AgentRunner, CancelReason, Canceller};
use lodestone_store::{event_kinds, NewEvent, StoreError};
use serde_json::{json, Value};
use tokio::sync::{mpsc::UnboundedReceiver, watch};

use crate::stop::Stop;

/// Most characters of one step in the question.
const MAX_STEP: usize = 240;
/// Most characters of a reason that are passed on.
const MAX_REASON: usize = 500;

/// The steps of a session since it was last looked at.
#[derive(Debug)]
struct Steps {
    folder: PathBuf,
    /// The same without links: Claude Code may name either.
    real: PathBuf,
    scope: Scope,
    every: usize,
    calls: usize,
    changed: bool,
    lines: Vec<String>,
}

/// What the last steps say.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    /// A file of the task was changed.
    Work,
    /// Nothing was changed. These are the steps.
    Unclear(Vec<String>),
}

impl Steps {
    fn new(folder: &Path, scope: Scope, every: usize) -> Self {
        Self {
            folder: folder.to_owned(),
            real: folder.canonicalize().unwrap_or_else(|_| folder.to_owned()),
            scope,
            every,
            calls: 0,
            changed: false,
            lines: Vec::new(),
        }
    }

    /// Takes in what the session did. After every so many tools it says what they were for.
    fn hear(&mut self, event: &StreamEvent) -> Option<Seen> {
        match event {
            StreamEvent::Text { text, .. } => self.lines.push(line("It said", text)),
            StreamEvent::ToolUse { name, input, .. } => {
                self.calls += 1;
                self.changed |= self.is_work(name, input);
                self.lines.push(line(name, &what_of(input)));
            }
            // Only when a tool is done: the next step can hear about it.
            StreamEvent::ToolResult { .. } if self.calls >= self.every => {
                self.calls = 0;
                let lines = std::mem::take(&mut self.lines);
                let changed = std::mem::take(&mut self.changed);
                return Some(if changed {
                    Seen::Work
                } else {
                    Seen::Unclear(lines)
                });
            }
            _ => {}
        }
        None
    }

    fn forget(&mut self) {
        self.calls = 0;
        self.changed = false;
        self.lines.clear();
    }

    /// Whether a tool changes a file of the task.
    fn is_work(&self, tool: &str, input: &Value) -> bool {
        let changes = matches!(tool, "Edit" | "MultiEdit" | "Write" | "NotebookEdit");
        let path = ["file_path", "notebook_path"].map(|key| input[key].as_str());
        let Some(path) = path.into_iter().flatten().next().filter(|_| changes) else {
            return false;
        };
        let path = Path::new(path);
        let inside = path.strip_prefix(&self.folder);
        let inside = inside.or_else(|_| path.strip_prefix(&self.real));
        let inside = inside.unwrap_or(path);
        self.scope
            .allows(&inside.to_string_lossy().replace('\\', "/"))
    }
}

/// What a tool is used for, in a few words.
fn what_of(input: &Value) -> String {
    let keys = [
        "command",
        "file_path",
        "notebook_path",
        "pattern",
        "what",
        "text",
    ];
    let known = keys.iter().find_map(|key| input[*key].as_str());
    known.map_or_else(|| input.to_string(), str::to_owned)
}

fn line(who: &str, text: &str) -> String {
    let text = mask(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    format!("- {who}: {}", start_of(&words.join(" "), MAX_STEP))
}

fn start_of(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

/// One session that is watched.
pub(crate) struct Watch<'a, R> {
    pub planner: &'a Planner<R>,
    pub project: &'a Project,
    pub task: &'a Task,
    pub folder: &'a Path,
    /// Where the hook looks for a message to the session.
    pub advice: &'a Path,
    /// The way to stop the session, as soon as it runs.
    pub session: watch::Receiver<Option<Canceller>>,
    /// Turns true when the session has ended.
    pub ended: watch::Receiver<bool>,
}

impl<R: AgentRunner> Watch<'_, R> {
    /// Looks at what the session does until it ends. The first time it has left its task it is told so.
    /// The second time in a row it is stopped, and the answer says why.
    pub async fn look(mut self, mut heard: UnboundedReceiver<StreamEvent>) -> Option<String> {
        let every = self.project.settings.drift_check_every as usize;
        let scope = Scope::new(&self.task.scope_paths).ok()?;
        let mut steps = Steps::new(self.folder, scope, every);
        let mut was_told = false;
        loop {
            let event = tokio::select! {
                biased;
                () = over(&mut self.ended) => return None,
                event = heard.recv() => event?,
            };
            let lines = match steps.hear(&event) {
                // Zero turns it off.
                None => continue,
                Some(_) if every == 0 => continue,
                Some(Seen::Work) => {
                    was_told = false;
                    continue;
                }
                Some(Seen::Unclear(lines)) => lines,
            };
            let Some(why) = self.left_for(&lines).await else {
                was_told = false;
                continue;
            };
            if *self.ended.borrow() {
                return None;
            }
            if was_told && self.advice.exists() {
                // It cannot read a message while each of its tools fails.
                continue;
            }
            if let Err(e) = self.keep(&why, was_told).await {
                tracing::warn!(error = %e, "it was not kept that a session left its task");
            }
            if was_told {
                let session = self.session.borrow().clone()?;
                session.cancel(CancelReason::Drift);
                return Some(why);
            }
            let text = format!(
                "Lodestone looked at your last steps: they are not about your task any more. {why} \
                 Go back to the task and finish it. If it cannot be done, call report_blocker."
            );
            if let Err(e) = advise(self.advice, &text) {
                tracing::warn!(error = %e, "a session was not told that it left its task");
            }
            was_told = true;
            // What it did before it could hear this does not count again.
            while heard.try_recv().is_ok() {}
            steps.forget();
        }
    }

    /// Asks what the steps are about. `None` when they are about the task, or nobody can say.
    async fn left_for(&mut self, lines: &[String]) -> Option<String> {
        let asking = Stop::default();
        let steps = lines.join("\n");
        let follow = |event| asking.follow(&event);
        let answer =
            self.planner
                .still_on_task(self.project, self.task, self.folder, &steps, follow);
        tokio::pin!(answer);
        let in_time = tokio::select! {
            answer = &mut answer => Some(answer),
            () = over(&mut self.ended) => None,
        };
        let Some(answer) = in_time else {
            // Nobody needs it any more. It still ends in order, with what it used.
            asking.ask();
            let _ = answer.await;
            return None;
        };
        match answer {
            Ok(answer) if answer.on_task => None,
            Ok(answer) => Some(start_of(&mask(answer.reason.trim()), MAX_REASON)),
            Err(e) => {
                tracing::warn!(error = %e, "nobody could say whether a session is on its task");
                None
            }
        }
    }

    async fn keep(&self, why: &str, stopped: bool) -> Result<(), StoreError> {
        let event = NewEvent::new(
            event_kinds::RUN_DRIFTED,
            Some(&self.project.id),
            Some(&self.task.id),
            json!({ "why": why, "stopped": stopped }),
        );
        self.planner.store().append_event(&event).await.map(|_| ())
    }
}

/// Waits until the session has ended.
async fn over(ended: &mut watch::Receiver<bool>) {
    let _ = ended.wait_for(|ended| *ended).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uses(name: &str, input: Value) -> StreamEvent {
        StreamEvent::ToolUse {
            message_id: None,
            id: "1".into(),
            name: name.into(),
            input,
            parent_tool_use_id: None,
        }
    }

    fn done() -> StreamEvent {
        StreamEvent::ToolResult {
            tool_use_id: "1".into(),
            is_error: false,
            content: String::new(),
            parent_tool_use_id: None,
            uuid: None,
        }
    }

    #[test]
    fn a_change_in_the_paths_of_the_task_is_work() {
        let scope = Scope::new(&["src/**".into()]).unwrap();
        let mut steps = Steps::new(Path::new("/data/T"), scope, 2);
        let edit = |path: &str| uses("Edit", json!({ "file_path": path }));
        let bash = || uses("Bash", json!({ "command": "ls\n  -la" }));
        let mut both = |first, second| {
            assert_eq!(steps.hear(&first), None);
            assert_eq!(steps.hear(&done()), None);
            assert_eq!(steps.hear(&second), None);
            steps.hear(&done())
        };
        assert_eq!(both(bash(), edit("/data/T/src/a.rs")), Some(Seen::Work));
        assert_eq!(both(edit("src/a.rs"), bash()), Some(Seen::Work));
        let other = both(bash(), edit("/data/T/other/a.rs"));
        let lines = vec!["- Bash: ls -la".into(), "- Edit: /data/T/other/a.rs".into()];
        assert_eq!(other, Some(Seen::Unclear(lines)));
        // Reading a file of the task is not yet work on it.
        let read = uses("Read", json!({ "file_path": "/data/T/src/a.rs" }));
        assert!(matches!(both(read, bash()), Some(Seen::Unclear(_))));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_behind_a_link_is_the_same_folder() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap().join("real");
        std::fs::create_dir_all(real.join("T/src")).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let scope = Scope::new(&["src/**".into()]).unwrap();
        let mut steps = Steps::new(&link.join("T"), scope, 1);
        steps.hear(&uses(
            "Edit",
            json!({ "file_path": real.join("T/src/a.rs") }),
        ));
        assert_eq!(steps.hear(&done()), Some(Seen::Work));
    }

    #[test]
    fn a_step_is_short_and_has_no_secrets() {
        let step = line(
            "Bash",
            &format!(
                "AWS_SECRET_ACCESS_KEY=abcdefghijklmnop1234 {}",
                "é ".repeat(500)
            ),
        );
        assert!(!step.contains("abcdefghijklmnop1234"), "{step}");
        assert!(step.chars().count() < MAX_STEP + 20);
    }
}
