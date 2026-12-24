//! The way of a task that finds something out: a session that only reads, a review of its result, and a document that
//! later tasks are told. Nothing of the project runs, and nothing in it changes.

use std::path::Path;

use lodestone_context::map::Map;
use lodestone_context::packet::Piece;
use lodestone_context::secrets::{is_secret, mask};
use lodestone_domain::research::document;
use lodestone_domain::verify::Report;
use lodestone_domain::{
    BudgetScope, Project, ResearchNote, RunExitStatus, RunKind, Task, TaskStatus,
};
use lodestone_git::{Vcs, Worktree};
use lodestone_planner::documents::Documents;
use lodestone_planner::run::{Known, PlanningError, PlanningEvent};
use lodestone_planner::templates::Template;
use lodestone_runner::stream::StreamEvent;
use lodestone_runner::AgentRunner;
use lodestone_store::{Store, StoreError};

use super::{
    branch_of, listed, stopped_early, worktree_of, TaskError, TaskEvent, TaskLoop, TaskStep,
    MAX_ROUNDS,
};
use crate::context::{dependencies, documents, links, research, Mapper};
use crate::facts::Facts;
use crate::stop::Stop;
use crate::verify::judged;

/// Most lines about what a session looked at.
const MAX_LOOKED_AT: usize = 200;
/// Most characters of one of them.
const MAX_LINE: usize = 300;
/// What the tool that opens a page says when the page is somewhere else, and was not read.
const MOVED: &str = "REDIRECT DETECTED";

/// What every attempt is told.
struct Told {
    rules: Piece,
    architecture: Piece,
    dependencies: Piece,
    research: Piece,
    links: Piece,
    map: Piece,
    files: String,
    /// How the project stands in git, for an answer.
    state: String,
}

/// How an attempt ended.
enum Ended {
    Right(ResearchNote),
    /// Another attempt may correct it.
    Refused(String),
    /// Another attempt would not help.
    Stuck(String),
}

impl<R: AgentRunner, V: Vcs> TaskLoop<R, V> {
    /// Finds out what the task asks for, until the review accepts it or a person is needed.
    pub(super) async fn find_out(
        &self,
        project: &Project,
        task: Task,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Task, TaskError> {
        on_event(TaskEvent::Step(TaskStep::Preparing, task.attempts + 1));
        let templates = self.planner.templates(project);
        for template in [
            Template::Research,
            Template::ResearchReview,
            Template::Purposes,
        ] {
            templates.load(template)?;
        }
        let root = Path::new(&project.root_path);
        let branch = branch_of(self.store(), &self.vcs, project, &task).await?;
        let changing = self.repository.lock().await;
        // It reads what a task would begin with.
        let tip = self.vcs.begin_in_folder(root, &branch).await?;
        let state = match task.is_answer() {
            true => {
                let facts = Facts::read(self.store(), project).await?;
                facts.told_with_changes(root, &tip).await?
            }
            false => String::new(),
        };
        let folder = worktree_of(self.planner.data_dir(), project, &task);
        let tree = self.vcs.add_worktree(root, &folder, &tip).await?;
        drop(changing);
        self.store().forget_going_on(&task.id).await?;
        let hidden = tree.path.clone();
        let hidden = tokio::task::spawn_blocking(move || take_secrets_away(&hidden)).await;
        hidden
            .map_err(std::io::Error::from)
            .and_then(|done| done)
            .map_err(TaskError::Secrets)?;

        let ended = self
            .rounds(project, task, &tree, state, stop, on_event)
            .await;
        let _changing = self.repository.lock().await;
        // Back as they were: what is different in a folder is kept when that is removed.
        if let Err(e) = self.vcs.restore(&tree).await {
            tracing::warn!(error = %e, "the files of a worktree were not brought back");
        }
        if let Err(e) = self.vcs.remove_worktree(root, &tree.path).await {
            tracing::warn!(error = %e, "a worktree was not removed");
        }
        ended
    }

    async fn rounds(
        &self,
        project: &Project,
        mut task: Task,
        tree: &Worktree,
        state: String,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Task, TaskError> {
        let id = task.id.clone();
        let told = self
            .told(project, &task, tree, state, stop, on_event)
            .await?;
        let max = i64::from(project.settings.max_attempts);
        loop {
            let ended = self
                .round(project, &task, tree, &told, stop, &mut *on_event)
                .await?;
            // First of all, so that it is there whatever happens to Lodestone now.
            if let Ended::Right(note) = &ended {
                publish(self.store(), project, &task, note).await?;
            }
            let used = self.store().increment_task_attempts(&id).await?;
            let reason = match ended {
                Ended::Right(_) => return Ok(self.set(&id, TaskStatus::Done, None).await?),
                Ended::Stuck(reason) => {
                    let to = TaskStatus::NeedsHuman;
                    return Ok(self.set(&id, to, Some(&reason)).await?);
                }
                Ended::Refused(reason) => reason,
            };
            self.set(&id, TaskStatus::Failed, Some(&reason)).await?;
            if used >= max {
                let to = TaskStatus::NeedsHuman;
                return Ok(self.set(&id, to, Some(&reason)).await?);
            }
            self.set(&id, TaskStatus::Ready, Some(&reason)).await?;
            task = self.set(&id, TaskStatus::InProgress, Some(&reason)).await?;
        }
    }

    async fn told(
        &self,
        project: &Project,
        task: &Task,
        tree: &Worktree,
        state: String,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Told, TaskError> {
        let mapper = Mapper {
            planner: &self.planner,
            vcs: &self.vcs,
            asking: &self.asking,
            stop,
        };
        let mut pass_on = |event| on_event(TaskEvent::Run(event));
        let map = match task.is_answer() {
            // The question says where to look, and a map can cost more than the answer.
            true => Piece::map(&Map::default(), 0),
            false => mapper.map(project, task, tree, &mut pass_on).await?,
        };
        let (rules, architecture) = documents(self.store(), project).await?;
        let all = self.store().list_tasks(&project.id).await?;
        let mut files = task.context_files.clone();
        files.retain(|f| !is_secret(f));
        Ok(Told {
            rules,
            architecture,
            dependencies: dependencies(task, &all),
            research: research(self.store(), project, task, &all).await?,
            links: links(self.store(), project, task).await?,
            map,
            files: listed(&files),
            state,
        })
    }

    /// One result and its review. With a result that only waits for its review, only that.
    async fn round(
        &self,
        project: &Project,
        task: &Task,
        tree: &Worktree,
        told: &Told,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Ended, TaskError> {
        stop.check()?;
        stop.check_pause()?;
        let kept = self.store().research_note(&task.id).await?;
        let found = match kept {
            Some(note) if note.waits && self.store().begin_check(&task.id).await? => Ok(note),
            earlier => {
                self.look_into(project, task, tree, told, earlier, stop, &mut *on_event)
                    .await
            }
        };
        let note = match found {
            Ok(note) => note,
            Err(TaskError::Run(PlanningError::Run {
                status: RunExitStatus::MaxTurns | RunExitStatus::LoopDetected,
                message,
            })) => return Ok(Ended::Refused(message)),
            Err(TaskError::Run(PlanningError::Rejected(why))) => {
                return Ok(Ended::Stuck(format!(
                    "The research gave no result that can be used, twice.\n{why}"
                )))
            }
            // Only this task used too much. The others can go on.
            Err(TaskError::Run(PlanningError::Budget(why))) if why.scope == BudgetScope::Task => {
                return Ok(Ended::Stuck(why.to_string()))
            }
            Err(e @ TaskError::Unread) => return Ok(Ended::Stuck(e.to_string())),
            Err(e) => return Err(e),
        };
        self.judge(project, task, tree, note, stop, on_event).await
    }

    /// Asks until there is a result that knows everything the user said. The task is `verifying` then.
    #[allow(clippy::too_many_arguments)] // all of it is needed for each question
    async fn look_into(
        &self,
        project: &Project,
        task: &Task,
        tree: &Worktree,
        told: &Told,
        mut earlier: Option<ResearchNote>,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<ResearchNote, TaskError> {
        on_event(TaskEvent::Step(TaskStep::Working, task.attempts + 1));
        for _ in 0..MAX_ROUNDS {
            // From now on the result before is not enough, whatever becomes of this question. Noted before the words count as
            // heard: nobody would know of them otherwise.
            if earlier.is_some() {
                self.store().research_note_is_over(&task.id).await?;
            }
            // It takes no messages while it runs. What was said until now is a part of its task.
            for message in self.store().list_messages(&task.id).await? {
                if message.heard_at.is_none() {
                    self.store().message_heard(&message.id).await?;
                }
            }
            let problems = self.problems(task, earlier.as_ref()).await?;
            let known = Known {
                rules: &told.rules,
                architecture: &told.architecture,
                dependencies: &told.dependencies,
                research: &told.research,
                links: &told.links,
                map: &told.map,
                problems: &problems,
            };
            let mut seen = Seen::default();
            let hear = |event| {
                seen.hear(&event);
                stop.follow(&event);
                on_event(TaskEvent::Run(event));
            };
            let (text, summary) = match task.is_answer() {
                true => {
                    let rules = &told.rules.text;
                    let answer =
                        self.planner
                            .answer(project, task, &tree.path, rules, &told.state, hear);
                    let answer = answer.await?;
                    (answer.text, answer.summary)
                }
                false => {
                    let answer = self
                        .planner
                        .research(project, task, &tree.path, &told.files, known, hear)
                        .await?;
                    let text = document(&task.title, &answer, &seen.opened());
                    (text, answer.summary)
                }
            };
            let runs = self.store().list_task_runs(&task.id).await?;
            let run = runs.into_iter().find(|r| r.kind == RunKind::Research);
            let gone = || StoreError::not_found("run", &task.id);
            let run = run.ok_or_else(gone)?;
            let note = ResearchNote {
                task_id: task.id.clone(),
                run_id: run.id,
                text: mask(text.trim()),
                summary: mask(summary.trim()),
                looked_at: mask(&seen.lines(&tree.path)),
                waits: true,
                created_at: run.ended_at.unwrap_or(run.started_at),
            };
            // It is paid for: a pause or a missing connection must not cost it.
            self.store().keep_research_note(&note).await?;
            stop.check()?;
            stop.check_pause()?;
            if self.store().begin_check(&task.id).await? {
                return Ok(note);
            }
            earlier = Some(note);
        }
        Err(TaskError::Unread)
    }

    /// What was wrong with the result before, and that result itself: most of it may be right.
    async fn problems(
        &self,
        task: &Task,
        earlier: Option<&ResearchNote>,
    ) -> Result<Piece, StoreError> {
        let runs = self.store().list_task_runs(&task.id).await?;
        let mut done = runs.iter().filter(|r| r.kind == RunKind::Research);
        let last = done.next();
        let mut text = String::new();
        if let Some(run) = last {
            let early = matches!(
                run.exit_status,
                RunExitStatus::MaxTurns | RunExitStatus::LoopDetected
            );
            if let Some(report) = &run.report {
                text = report.problems();
            } else if early {
                text = stopped_early(run.error.as_deref().unwrap_or_default());
            }
        }
        if let Some(note) = earlier {
            text = format!("{text}\n\nThe earlier result:\n\n{}", note.text);
        }
        let text = text.trim();
        if text.is_empty() {
            return Ok(Piece::nothing_wrong());
        }
        Ok(Piece::problems(text, task.attempts.max(1)))
    }

    async fn judge(
        &self,
        project: &Project,
        task: &Task,
        tree: &Worktree,
        note: ResearchNote,
        stop: &Stop,
        on_event: &mut (impl FnMut(TaskEvent) + Send),
    ) -> Result<Ended, TaskError> {
        if task.is_answer() {
            // The user reads it. Nothing else depends on it.
            return Ok(Ended::Right(note));
        }
        let run = self.store().get_run(&note.run_id).await?;
        // Lodestone was closed before it was a document, or before it was noted that it is refused.
        if let Some(report) = run.report {
            if report.passed() {
                return Ok(Ended::Right(note));
            }
            self.store().research_note_is_over(&task.id).await?;
            return Ok(Ended::Refused(report.reason()));
        }
        on_event(TaskEvent::Step(TaskStep::Checking, task.attempts + 1));
        let hear = |event: PlanningEvent| {
            stop.follow(&event);
            on_event(TaskEvent::Run(event));
        };
        let answer = self
            .planner
            .review_research(project, task, &tree.path, &note, hear)
            .await;
        let answer = match answer {
            Ok(answer) => answer,
            // It may be right. A person can judge it.
            Err(PlanningError::Rejected(why)) => {
                return Ok(Ended::Stuck(format!(
                    "The review gave no answer that can be used, twice.\n{why}"
                )))
            }
            Err(PlanningError::Budget(why)) if why.scope == BudgetScope::Task => {
                return Ok(Ended::Stuck(not_reviewed(&why)))
            }
            // It is ready again, and only its review is missing.
            Err(e) => return Err(e.into()),
        };
        let report = Report {
            checks: vec![judged(&answer)],
            criteria: answer.criteria,
        };
        self.store().set_run_report(&note.run_id, &report).await?;
        if report.passed() {
            return Ok(Ended::Right(note));
        }
        self.store().research_note_is_over(&task.id).await?;
        Ok(Ended::Refused(report.reason()))
    }
}

/// Removes what may hold secrets from the folder of a research task, and links that lead out of it. The session can reach
/// the web, and a page could ask for them. The folder is Lodestone's own copy.
fn take_secrets_away(root: &Path) -> std::io::Result<()> {
    let real = root.canonicalize()?;
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            let inside = path.strip_prefix(root).unwrap_or(&path);
            // Where git finds the rest of the repository.
            if inside == Path::new(".git") {
                continue;
            }
            if kind.is_dir() {
                folders.push(path);
                continue;
            }
            let leads_out =
                || kind.is_symlink() && !path.canonicalize().is_ok_and(|p| p.starts_with(&real));
            if is_secret(&inside.to_string_lossy()) || leads_out() {
                std::fs::remove_file(&path)?;
            }
        }
    }
    Ok(())
}

/// What a person is told whose result waits only for its review.
pub(super) fn not_reviewed(why: &impl std::fmt::Display) -> String {
    format!(
        "The result is there, but it was not reviewed: {why} Then choose \"Try again\": only the review is made again. \
         Or read the result yourself, then choose \"Mark as done\"."
    )
}

/// Makes a document of the result, and the summary that the next tasks are told. An answer is only for the user.
pub(crate) async fn publish(
    store: &Store,
    project: &Project,
    task: &Task,
    note: &ResearchNote,
) -> Result<(), TaskError> {
    if !task.is_answer() {
        Documents::new(store, project)
            .put_research(task, &note.text)
            .await?;
    }
    store
        .set_task_result(&task.id, Some(&note.summary), None)
        .await?;
    Ok(())
}

/// What a session looked at, by its own calls and not by its words.
#[derive(Debug, Default)]
struct Seen {
    looks: Vec<Look>,
}

#[derive(Debug)]
struct Look {
    call: String,
    tool: String,
    /// The page, the file or the words.
    what: String,
    /// It had a result.
    worked: bool,
}

impl Seen {
    fn hear(&mut self, event: &PlanningEvent) {
        match event {
            PlanningEvent::Step(StreamEvent::ToolUse {
                id, name, input, ..
            }) => {
                let key = match name.as_str() {
                    "WebFetch" => "url",
                    "WebSearch" => "query",
                    "Read" => "file_path",
                    "Grep" | "Glob" => "pattern",
                    _ => return,
                };
                let what = input[key].as_str().unwrap_or_default();
                self.looks.push(Look {
                    call: id.clone(),
                    tool: name.clone(),
                    what: what.chars().filter(|c| !c.is_control()).collect(),
                    worked: false,
                });
            }
            PlanningEvent::Step(StreamEvent::ToolResult {
                tool_use_id,
                is_error,
                content,
                ..
            }) => {
                let look = self.looks.iter_mut().find(|l| l.call == *tool_use_id);
                if let Some(look) = look {
                    look.worked = !is_error && !content.starts_with(MOVED);
                }
            }
            _ => {}
        }
    }

    /// The pages that were read.
    fn opened(&self) -> Vec<String> {
        let read = |l: &&Look| l.tool == "WebFetch" && l.worked;
        self.looks
            .iter()
            .filter(read)
            .map(|l| l.what.clone())
            .collect()
    }

    /// One line for each, for who judges the result. What was looked at twice is there once.
    fn lines(&self, folder: &Path) -> String {
        let folder = format!("{}/", folder.display());
        let mut lines: Vec<String> = Vec::new();
        for look in &self.looks {
            let word = match look.tool.as_str() {
                "WebFetch" => "opened the page",
                "WebSearch" => "searched the web for",
                "Read" => "read the file",
                _ => "searched the files for",
            };
            let what = look.what.replace(&folder, "");
            let what: String = what.chars().take(MAX_LINE).collect();
            let note = if look.worked {
                ""
            } else {
                " (without a result)"
            };
            let line = format!("- {word} {what}{note}");
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        if lines.is_empty() {
            return "- nothing".to_owned();
        }
        // Pages count more than files, which the reviewer can read too.
        lines.sort_by_key(|l| !l.starts_with("- opened the page"));
        let more = lines.len().saturating_sub(MAX_LOOKED_AT);
        lines.truncate(MAX_LOOKED_AT);
        if more > 0 {
            lines.push(format!("- and {more} more"));
        }
        lines.join("\n")
    }
}
