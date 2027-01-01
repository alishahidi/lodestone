//! Planning runs: ask Claude Code without letting it change anything, check the answer, and ask once more when it is wrong.

use std::path::{Path, PathBuf};

use lodestone_budget::Blocked;
use lodestone_context::packet::{inside, packet, Piece};
use lodestone_context::secrets::mask;
use lodestone_domain::changes::answer::ChangeSetAnswer;
use lodestone_domain::code::{LinesAnswer, NotesAnswer};
use lodestone_domain::conflicts::ExplainedAnswer;
use lodestone_domain::design::DesignAnswer;
use lodestone_domain::facts::{RulesAnswer, USUAL_PATTERN};
use lodestone_domain::inbox::answer::{AlignmentAnswer, ProposalsAnswer};
use lodestone_domain::plan::{DocumentsAnswer, QuestionsAnswer, Roadmap, SizeAnswer};
use lodestone_domain::purposes::PurposesAnswer;
use lodestone_domain::research::{ReplyAnswer, ResearchAnswer, ResearchNote};
use lodestone_domain::understand::{Given, Understood};
use lodestone_domain::verify::ReviewAnswer;
use lodestone_domain::walk::{BroughtFile, SafetyAnswer};
use lodestone_domain::watch::WatchAnswer;
use lodestone_domain::GitWords;
use lodestone_domain::{
    AttachedTo, JobSize, Project, ProjectSettings, RunExitStatus, RunKind, Task, TaskSize,
    Timestamp, Workspace,
};
use lodestone_git::{copied, values_in_files};
use lodestone_library::SessionLibrary;
use lodestone_runner::{AgentRunner, Attachment, RunOutcome, RunSpec, RunnerError};
use lodestone_store::{new_id, NewRun, NewWorkspaceRun, Store, StoreError};

use crate::answer::{
    alignment_schema, change_set_schema, design_schema, documents_schema, explained_schema,
    git_words_schema, lines_schema, notes_schema, proposals_schema, purposes_schema,
    questions_schema, read_alignment, read_change_set, read_design, read_documents, read_explained,
    read_git_words, read_lines, read_notes, read_proposals, read_purposes, read_questions,
    read_reply, read_research, read_review, read_roadmap, read_rules, read_safety, read_size,
    read_understood, read_watch, reply_schema, research_schema, review_schema, roadmap_schema,
    rules_schema, safety_schema, size_schema, understood_schema, watch_schema, Rejected,
};
use crate::attached::{for_a_plan, with_files, Told};
use crate::documents::DocumentError;
pub use crate::recorded::PlanningEvent;
use crate::recorded::{run_recorded, NewRecord};
use crate::templates::{LoadedTemplate, Template, TemplateError, Templates};

/// Why planning gave no answer.
#[derive(Debug, thiserror::Error)]
pub enum PlanningError {
    /// The user's own prompt cannot be used. Nothing was run.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// Claude Code could not be started.
    #[error(transparent)]
    Start(#[from] RunnerError),
    /// The run did not finish: it failed, reached a limit or was cancelled.
    #[error("{message}")]
    Run {
        /// How it ended.
        status: RunExitStatus,
        /// Readable reason.
        message: String,
    },
    /// The limit of the user's Claude plan is reached. The session can go on after it.
    #[error("{message}")]
    PlanLimit {
        /// When it ends.
        until: Timestamp,
        /// The same for people.
        message: String,
    },
    /// A limit does not let the run start, or stopped it.
    #[error(transparent)]
    Budget(#[from] Blocked),
    /// The second answer was wrong too.
    #[error(transparent)]
    Rejected(#[from] Rejected),
    /// A document could not be read or written.
    #[error(transparent)]
    Document(#[from] DocumentError),
    /// The run could not be recorded.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// How the file ends with what the library tells a run. It stands beside its log.
pub const TOLD_FILE: &str = "instructions.md";

/// What one kind of planning run needs.
struct Job {
    /// The task it is about, for a review.
    task_id: Option<String>,
    /// The folder Claude Code reads.
    folder: PathBuf,
    /// More folders that it reads.
    others: Vec<PathBuf>,
    kind: RunKind,
    max_turns: u32,
    schema: String,
    template: Template,
    /// Pictures and PDFs that come with the prompt.
    attachments: Vec<Attachment>,
    /// The model of its task, when that names one.
    model: Option<String>,
    /// It may search the web and open pages.
    web: bool,
    /// All it may know is in its prompt, so it gets no tools.
    is_told_all: bool,
    /// What its prompt is made of, when the user can look at that.
    pieces: Vec<Piece>,
    /// Files of the user that it must not read, with the folder they are in.
    closed: Vec<(PathBuf, Vec<String>)>,
}

impl Job {
    /// A run that reads one folder, for no task in particular.
    fn new(
        folder: impl Into<PathBuf>,
        kind: RunKind,
        max_turns: u32,
        template: Template,
        schema: String,
    ) -> Self {
        Self {
            task_id: None,
            folder: folder.into(),
            others: vec![],
            closed: vec![],
            kind,
            max_turns,
            schema,
            template,
            attachments: vec![],
            model: None,
            web: false,
            is_told_all: false,
            pieces: vec![],
        }
    }

    /// Whether the work goes on without its answer.
    fn is_only_help(&self) -> bool {
        matches!(self.kind, RunKind::Summarize | RunKind::Watch)
    }

    /// Whether all it may know is in its prompt. What somebody dropped can be a stranger's text, and must
    /// not make a session look around on this computer.
    fn has_no_tools(&self) -> bool {
        self.is_told_all || self.is_only_help() || self.kind == RunKind::Propose
    }
}

/// Whose run it is: that says which prompts, models and limits count.
#[derive(Clone, Copy)]
enum Asker<'a> {
    Project(&'a Project),
    Workspace(&'a Workspace),
}

/// What a review judges a change by, all of it as text.
#[derive(Debug, Clone, Copy)]
pub struct Evidence<'a> {
    /// What was agreed on with linked projects, where the task touches it.
    pub links: &'a str,
    /// What linked projects told the task.
    pub messages: &'a str,
    /// What was found already.
    pub checks: &'a str,
    /// The patch.
    pub change: &'a str,
}

/// What a design review looks at besides the files.
#[derive(Debug, Clone, Copy)]
pub struct Look<'a> {
    /// The project's rules.
    pub rules: &'a str,
    /// The paths that the task may change, as a list.
    pub scope: &'a str,
    /// The change as a patch.
    pub change: &'a str,
    /// What the pictures show, or why there are none.
    pub about: &'a str,
    /// Pictures of the running screens.
    pub pictures: &'a [Attachment],
}

/// What a research run is told besides its task, each part as text.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    /// The project's rules.
    pub rules: &'a Piece,
    /// Its architecture.
    pub architecture: &'a Piece,
    /// What the tasks before it did.
    pub dependencies: &'a Piece,
    /// What was found out before.
    pub research: &'a Piece,
    /// What was agreed on with linked projects.
    pub links: &'a Piece,
    /// The files of the project.
    pub map: &'a Piece,
    /// What was wrong with an earlier result.
    pub problems: &'a Piece,
}

/// The tools with which a session looks on the web.
const WEB_TOOLS: [&str; 2] = ["WebSearch", "WebFetch"];

/// What a session with a way to the web never reads, also when it is in git. A page could ask for it.
const SECRET_FILES: [&str; 8] = [
    "Read(**/.env*)",
    "Read(**/*.env)",
    "Read(**/*.pem)",
    "Read(**/*.key)",
    "Read(**/*.p12)",
    "Read(**/id_rsa*)",
    "Read(**/*credentials*)",
    "Read(**/*secrets*)",
];

/// Asks Claude Code to plan. Every run is recorded in the database with its usage and its log.
#[derive(Debug, Clone)]
pub struct Planner<R> {
    runner: R,
    pub(crate) store: Store,
    data_dir: PathBuf,
}

/// What Claude Code is told about a change in several projects.
pub(crate) struct ChangeTexts<'a> {
    pub(crate) request: &'a str,
    pub(crate) projects: &'a str,
    pub(crate) links: &'a str,
    /// The plan that is there, and what the user wants to be different in it.
    pub(crate) again: Option<[&'a str; 2]>,
}

impl<R: AgentRunner> Planner<R> {
    /// `data_dir` is the app's data folder: it holds the run logs, and the user's own prompts.
    pub fn new(runner: R, store: Store, data_dir: impl Into<PathBuf>) -> Self {
        Self {
            runner,
            store,
            data_dir: data_dir.into(),
        }
    }

    /// Sizes a request. `on_event` hears about each run and what it does.
    pub async fn size(
        &self,
        project: &Project,
        request: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<SizeAnswer, PlanningError> {
        let request = self.request_of(project, request, false).await?;
        let mut job = Job::new(
            &project.root_path,
            RunKind::Route,
            20,
            Template::Size,
            size_schema(),
        );
        job.attachments = request.files;
        let values = [("request", request.text.as_str())];
        self.ask(Asker::Project(project), &job, &values, read_size, on_event)
            .await
    }

    /// Asks what must be known before planning. `on_event` as in [`Planner::size`].
    pub async fn questions(
        &self,
        project: &Project,
        request: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<QuestionsAnswer, PlanningError> {
        let request = self.request_of(project, request, false).await?;
        let mut job = Job::new(
            &project.root_path,
            RunKind::Plan,
            40,
            Template::Questions,
            questions_schema(),
        );
        job.attachments = request.files;
        let values = [("request", request.text.as_str())];
        self.ask(
            Asker::Project(project),
            &job,
            &values,
            read_questions,
            on_event,
        )
        .await
    }

    /// Writes the documents that guide the work. `answers` and `documents` are what was asked and
    /// what exists already, as text. `on_event` as in [`Planner::size`].
    pub async fn documents(
        &self,
        project: &Project,
        request: &str,
        answers: &str,
        documents: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<DocumentsAnswer, PlanningError> {
        let request = self.request_of(project, request, false).await?;
        let mut job = Job::new(
            &project.root_path,
            RunKind::Plan,
            60,
            Template::Documents,
            documents_schema(),
        );
        job.attachments = request.files;
        let values = [
            ("request", request.text.as_str()),
            ("answers", answers),
            ("documents", documents),
        ];
        self.ask(
            Asker::Project(project),
            &job,
            &values,
            read_documents,
            on_event,
        )
        .await
    }

    /// Plans milestones and tasks for a request of this size. `background` is what is decided
    /// already, as text. `on_event` as in [`Planner::size`].
    pub async fn roadmap(
        &self,
        project: &Project,
        request: &str,
        size: JobSize,
        background: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<Roadmap, PlanningError> {
        let request = self.request_of(project, request, true).await?;
        let mut job = Job::new(
            &project.root_path,
            RunKind::Plan,
            60,
            Template::Roadmap,
            roadmap_schema(),
        );
        job.attachments = request.files;
        let values = [
            ("request", request.text.as_str()),
            ("size", size.as_str()),
            ("background", background),
        ];
        let read = |json: &str| read_roadmap(json, size);
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Judges whether a change in `folder` meets a task's criteria. `on_event` as in [`Planner::size`].
    pub async fn review(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        evidence: Evidence<'_>,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ReviewAnswer, PlanningError> {
        let job = Job {
            task_id: Some(task.id.clone()),
            ..Job::new(
                folder.to_owned(),
                RunKind::Verify,
                30,
                Template::Review,
                review_schema(),
            )
        };
        let text = self.task_as_it_is_now(task).await?;
        let values = [
            ("task", text.as_str()),
            ("criteria", &numbered(&task.acceptance_criteria)),
            ("links", evidence.links),
            ("messages", evidence.messages),
            ("checks", evidence.checks),
            ("change", evidence.change),
        ];
        let read = |json: &str| read_review(json, task.acceptance_criteria.len());
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Judges the design of a change that people see on a screen. `on_event` as in [`Planner::size`].
    pub async fn review_design(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        look: Look<'_>,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<DesignAnswer, PlanningError> {
        let job = Job {
            task_id: Some(task.id.clone()),
            attachments: look.pictures.to_vec(),
            ..Job::new(
                folder,
                RunKind::Review,
                40,
                Template::DesignReview,
                design_schema(),
            )
        };
        let text = self.task_as_it_is_now(task).await?;
        let values = [
            ("task", text.as_str()),
            ("rules", look.rules),
            ("scope", look.scope),
            ("pictures", look.about),
            ("change", look.change),
        ];
        self.ask(
            Asker::Project(project),
            &job,
            &values,
            read_design,
            on_event,
        )
        .await
    }

    /// Finds out what a research task asks for, in `folder`. `files` are those that it reads first, as text. `on_event` as in
    /// [`Planner::size`].
    pub async fn research(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        files: &str,
        known: Known<'_>,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ResearchAnswer, PlanningError> {
        let settings = &project.settings;
        let text = self.task_as_it_is_now(task).await?;
        let material = self.store.task_material(&task.id).await?;
        let Told {
            text,
            files: attachments,
        } = with_files(&text, &material);
        let criteria = numbered(&task.acceptance_criteria);
        let whole = [text.as_str(), &criteria, files].join("\n");
        let all = [
            known.rules,
            known.architecture,
            &Piece::task(whole, task.feedback.is_some()),
            known.dependencies,
            known.research,
            known.links,
            known.map,
            known.problems,
        ];
        let job = Job {
            task_id: Some(task.id.clone()),
            model: task.model.clone(),
            attachments,
            web: settings.research_web,
            pieces: all.into_iter().cloned().collect(),
            ..Job::new(
                folder,
                RunKind::Research,
                settings.max_turns_for(task.size),
                Template::Research,
                research_schema(),
            )
        };
        let values = [
            ("rules", known.rules.text.as_str()),
            ("architecture", &known.architecture.text),
            ("task", &text),
            ("criteria", &criteria),
            ("files", files),
            ("dependencies", &known.dependencies.text),
            ("research", &known.research.text),
            ("links", &known.links.text),
            ("map", &known.map.text),
            ("problems", &known.problems.text),
        ];
        self.ask(
            Asker::Project(project),
            &job,
            &values,
            read_research,
            on_event,
        )
        .await
    }

    /// Judges whether the result of a research task meets its criteria. `looked_at` is what the session opened and searched
    /// for. `on_event` as in [`Planner::size`].
    pub async fn review_research(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        note: &ResearchNote,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ReviewAnswer, PlanningError> {
        let job = Job {
            task_id: Some(task.id.clone()),
            ..Job::new(
                folder,
                RunKind::Verify,
                30,
                Template::ResearchReview,
                review_schema(),
            )
        };
        let text = self.task_as_it_is_now(task).await?;
        let values = [
            ("task", text.as_str()),
            ("criteria", &numbered(&task.acceptance_criteria)),
            ("looked_at", &inside("looked_at", &note.looked_at)),
            ("result", &inside("result", &note.text)),
        ];
        let read = |json: &str| read_review(json, task.acceptance_criteria.len());
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Says what files are for, before the work on a task. `files` are their paths and what they declare, as
    /// text. `on_event` as in [`Planner::size`].
    pub async fn purposes(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        files: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<PurposesAnswer, PlanningError> {
        let job = Job {
            task_id: Some(task.id.clone()),
            ..Job::new(
                folder.to_owned(),
                RunKind::Summarize,
                10,
                Template::Purposes,
                purposes_schema(),
            )
        };
        let values = [("files", files)];
        self.ask(
            Asker::Project(project),
            &job,
            &values,
            read_purposes,
            on_event,
        )
        .await
    }

    /// Writes `what`, such as the name of a branch, by the project's own rules for git. `work` says what it is about.
    /// `on_event` as in [`Planner::size`].
    pub async fn git_words(
        &self,
        project: &Project,
        what: &str,
        work: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<GitWords, PlanningError> {
        let job = Job::new(
            &project.root_path,
            RunKind::Summarize,
            10,
            Template::GitWords,
            git_words_schema(),
        );
        let settings = &project.settings.branches;
        let names = format!(
            "Names of branches look like {}.",
            settings.pattern.as_deref().unwrap_or(USUAL_PATTERN)
        );
        let rules = format!("{names}\n{}", settings.rules);
        let values = [("what", what), ("rules", rules.trim()), ("work", work)];
        self.ask(
            Asker::Project(project),
            &job,
            &values,
            read_git_words,
            on_event,
        )
        .await
    }

    /// Says what a request asks for, with `correction` for what the user said about the answer before. `state` is how the
    /// project stands in git, as text. `on_event` as in [`Planner::size`].
    pub async fn understand(
        &self,
        project: &Project,
        request: &str,
        correction: &str,
        state: &str,
        given: &Given,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<Understood, PlanningError> {
        let job = Job {
            is_told_all: true,
            ..Job::new(
                &project.root_path,
                RunKind::Route,
                5,
                Template::Understand,
                understood_schema(),
            )
        };
        let values = [
            ("request", request),
            ("correction", correction),
            ("state", state),
        ];
        let read = |json: &str| read_understood(json, request, correction, given);
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Answers a request that changes nothing, by reading in `folder`. `on_event` as in [`Planner::size`].
    pub async fn answer(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        rules: &str,
        state: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ReplyAnswer, PlanningError> {
        let material = self.store.task_material(&task.id).await?;
        let Told {
            text,
            files: attachments,
        } = with_files(&self.task_as_it_is_now(task).await?, &material);
        let job = Job {
            task_id: Some(task.id.clone()),
            model: task.model.clone(),
            attachments,
            ..Job::new(
                folder,
                RunKind::Research,
                project.settings.max_turns_for(task.size),
                Template::Answer,
                reply_schema(),
            )
        };
        let values = [("task", text.as_str()), ("rules", rules), ("state", state)];
        self.ask(Asker::Project(project), &job, &values, read_reply, on_event)
            .await
    }

    /// Looks at a prepared merge in `folder`, which holds the project after it. `about` is the request, the merge, the rules and
    /// the change as text; `files` are those it changes. `others` are folders of linked projects, each with the files in it that must
    /// not be read. `on_event` as in [`Planner::size`].
    pub async fn look_at_merge(
        &self,
        project: &Project,
        folder: &Path,
        others: &[(PathBuf, Vec<String>)],
        [request, merge, rules, change]: [&str; 4],
        files: &[BroughtFile],
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<SafetyAnswer, PlanningError> {
        let turns = project.settings.max_turns_for(TaskSize::M);
        let job = Job {
            others: others.iter().map(|(folder, _)| folder.clone()).collect(),
            closed: others.to_vec(),
            ..Job::new(
                folder,
                RunKind::Research,
                turns,
                Template::Safety,
                safety_schema(),
            )
        };
        let values = [
            ("request", request),
            ("merge", merge),
            ("rules", rules),
            ("change", change),
        ];
        let read = |json: &str| read_safety(json, files);
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Answers a question that belongs to no task, by reading in `folder`. `on_event` as in [`Planner::size`].
    pub async fn answer_about(
        &self,
        project: &Project,
        folder: &Path,
        [question, rules, state]: [&str; 3],
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ReplyAnswer, PlanningError> {
        let job = Job::new(
            folder,
            RunKind::Research,
            project.settings.max_turns_for(TaskSize::S),
            Template::Answer,
            reply_schema(),
        );
        let values = [("task", question), ("rules", rules), ("state", state)];
        self.ask(Asker::Project(project), &job, &values, read_reply, on_event)
            .await
    }

    /// Explains the places of a merge that do not fit, and says which lines to take. `places` are `count` numbered places as
    /// text. `on_event` as in [`Planner::size`].
    pub async fn explain_merge(
        &self,
        project: &Project,
        [ours, theirs]: [&str; 2],
        places: &str,
        count: usize,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<ExplainedAnswer, PlanningError> {
        let job = Job {
            is_told_all: true,
            ..Job::new(
                &project.root_path,
                RunKind::Plan,
                5,
                Template::Resolve,
                explained_schema(),
            )
        };
        let values = [("ours", ours), ("theirs", theirs), ("places", places)];
        let read = |json: &str| read_explained(json, count);
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Finds the rules for git in some files of the project, which are given as paths and texts. `on_event` as in
    /// [`Planner::size`].
    pub async fn rules_in(
        &self,
        project: &Project,
        files: &[(String, String)],
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<RulesAnswer, PlanningError> {
        let job = Job {
            is_told_all: true,
            ..Job::new(
                &project.root_path,
                RunKind::Route,
                5,
                Template::Facts,
                rules_schema(),
            )
        };
        let told = files
            .iter()
            .map(|(path, text)| format!("File {path}:\n{text}"));
        let told = told.collect::<Vec<_>>().join("\n\n");
        let values = [("files", told.as_str())];
        let read = |json: &str| read_rules(json, files);
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Changes some lines of one file as the user says. `told` is the wish, the path, the lines and the file around them. Nothing
    /// is written. `on_event` as in [`Planner::size`].
    pub async fn change_lines(
        &self,
        project: &Project,
        [wish, path, lines, file]: [&str; 4],
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<LinesAnswer, PlanningError> {
        let job = Job {
            is_told_all: true,
            ..Job::new(
                &project.root_path,
                RunKind::Research,
                5,
                Template::Lines,
                lines_schema(),
            )
        };
        let values = [
            ("wish", wish),
            ("path", path),
            ("lines", lines),
            ("file", file),
        ];
        self.ask(Asker::Project(project), &job, &values, read_lines, on_event)
            .await
    }

    /// Looks at what is not committed and gives notes at its lines. `files` are the paths that it changes and how many lines each
    /// has now. `on_event` as in [`Planner::size`].
    pub async fn notes_on_change(
        &self,
        project: &Project,
        [rules, links, change]: [&str; 3],
        files: &[(String, u32)],
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<NotesAnswer, PlanningError> {
        let job = Job::new(
            &project.root_path,
            RunKind::Research,
            project.settings.max_turns_for(TaskSize::M),
            Template::Notes,
            notes_schema(),
        );
        let values = [("rules", rules), ("links", links), ("change", change)];
        let read = |json: &str| read_notes(json, files);
        self.ask(Asker::Project(project), &job, &values, read, on_event)
            .await
    }

    /// Says whether a session still works on its task. `steps` is what it did last, as text. `on_event` as
    /// in [`Planner::size`].
    pub async fn still_on_task(
        &self,
        project: &Project,
        task: &Task,
        folder: &Path,
        steps: &str,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<WatchAnswer, PlanningError> {
        let job = Job {
            task_id: Some(task.id.clone()),
            ..Job::new(
                folder.to_owned(),
                RunKind::Watch,
                5,
                Template::Watch,
                watch_schema(),
            )
        };
        let text = self.task_as_it_is_now(task).await?;
        let paths = task.scope_paths.iter().map(|p| format!("- {p}"));
        let values = [
            ("task", text.as_str()),
            ("criteria", &numbered(&task.acceptance_criteria)),
            ("scope", &paths.collect::<Vec<_>>().join("\n")),
            ("steps", steps),
        ];
        self.ask(Asker::Project(project), &job, &values, read_watch, on_event)
            .await
    }

    /// Turns what somebody dropped into the Inbox of a workspace into proposals. `library`, `projects` and
    /// `material` are texts; the pictures and PDFs are `attachments`. `check` looks at the answer, and gives
    /// what can be used of it. `on_event` as in [`Planner::size`].
    pub async fn propose<T: Send>(
        &self,
        workspace: &Workspace,
        [library, projects, material]: [&str; 3],
        attachments: Vec<Attachment>,
        check: impl Fn(ProposalsAnswer) -> Result<T, Rejected> + Send + Sync,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let job = self.proposing(Template::Inbox, proposals_schema(), attachments)?;
        self.proposals(
            workspace,
            &job,
            [library, projects, material],
            check,
            on_event,
        )
        .await
    }

    /// Asks what to change in the library so that it is as the user wants it. The rest is as in [`Planner::propose`].
    pub async fn wish<T: Send>(
        &self,
        workspace: &Workspace,
        texts: [&str; 3],
        check: impl Fn(ProposalsAnswer) -> Result<T, Rejected> + Send + Sync,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let job = self.proposing(Template::Wish, proposals_schema(), vec![])?;
        self.proposals(workspace, &job, texts, check, on_event)
            .await
    }

    async fn proposals<T: Send>(
        &self,
        workspace: &Workspace,
        job: &Job,
        [library, projects, material]: [&str; 3],
        check: impl Fn(ProposalsAnswer) -> Result<T, Rejected> + Send + Sync,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let values = [
            ("library", library),
            ("projects", projects),
            ("material", material),
        ];
        let read = |json: &str| read_proposals(json).and_then(&check);
        self.ask(Asker::Workspace(workspace), job, &values, read, on_event)
            .await
    }

    /// Asks how to bring the library of a workspace in line. The rest is as in [`Planner::propose`].
    pub async fn align<T: Send>(
        &self,
        workspace: &Workspace,
        [library, projects]: [&str; 2],
        check: impl Fn(AlignmentAnswer) -> Result<T, Rejected> + Send + Sync,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let job = self.proposing(Template::Align, alignment_schema(), vec![])?;
        let values = [("library", library), ("projects", projects)];
        let read = |json: &str| read_alignment(json).and_then(&check);
        self.ask(Asker::Workspace(workspace), &job, &values, read, on_event)
            .await
    }

    /// A run for a workspace that ends in proposals.
    fn proposing(
        &self,
        template: Template,
        schema: String,
        attachments: Vec<Attachment>,
    ) -> Result<Job, PlanningError> {
        Ok(Job {
            attachments,
            ..Job::new(self.empty_folder()?, RunKind::Propose, 5, template, schema)
        })
    }

    /// An empty folder of Lodestone's own: nothing that is there reaches a session.
    fn empty_folder(&self) -> Result<PathBuf, DocumentError> {
        let folder = self.data_dir.join("scratch");
        std::fs::create_dir_all(&folder).map_err(lodestone_files::at(&folder))?;
        Ok(folder)
    }

    /// Plans one change in several projects, which are in `folders`. `check` looks at the answer, and gives what can be used
    /// of it. `on_event` as in [`Planner::size`].
    pub(crate) async fn change_set<T: Send>(
        &self,
        workspace: &Workspace,
        folders: Vec<PathBuf>,
        ChangeTexts {
            request,
            projects,
            links,
            again,
        }: ChangeTexts<'_>,
        attachments: Vec<Attachment>,
        check: impl Fn(ChangeSetAnswer) -> Result<T, Rejected> + Send + Sync,
        on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let mut closed = Vec::new();
        for folder in &folders {
            if let Some(project) = self.store.project_in(folder).await? {
                closed.push((folder.clone(), project.settings.copied_files));
            }
        }
        let job = Job {
            others: folders,
            closed,
            attachments,
            // None of the projects is more at home than the others, so every path has to be a whole one.
            ..Job::new(
                self.empty_folder()?,
                RunKind::Plan,
                100,
                match again {
                    Some(_) => Template::Revise,
                    None => Template::Changes,
                },
                change_set_schema(),
            )
        };
        let values = [
            ("request", request),
            ("projects", projects),
            ("links", links),
        ];
        let read = |json: &str| read_change_set(json).and_then(&check);
        let asker = Asker::Workspace(workspace);
        let Some([plan, wish]) = again else {
            return self.ask(asker, &job, &values, read, on_event).await;
        };
        let templates = self.templates_of(asker);
        let prompt = templates.load(Template::Changes)?.fill(&values);
        let values = [("prompt", prompt.as_str()), ("plan", plan), ("wish", wish)];
        self.ask(asker, &job, &values, read, on_event).await
    }

    /// A request of a project with everything that is attached to it. For a plan with tasks, also how these get it.
    async fn request_of(
        &self,
        project: &Project,
        request: &str,
        is_plan: bool,
    ) -> Result<Told, StoreError> {
        let to = AttachedTo::Project(project.id.clone());
        let material = self.store.attached_material(&to).await?;
        let told = with_files(request, &material);
        Ok(if is_plan {
            for_a_plan(told, &material)
        } else {
            told
        })
    }

    /// What a task asks for, with what the user said while it was worked on.
    async fn task_as_it_is_now(&self, task: &Task) -> Result<String, StoreError> {
        let messages = self.store.list_messages(&task.id).await?;
        let heard = messages.iter().filter(|m| m.heard_at.is_some());
        let said: Vec<_> = heard.map(|m| format!("- {}", m.text)).collect();
        let text = task_text(task);
        Ok(if said.is_empty() {
            text
        } else {
            let said = said.join("\n");
            format!("{text}\n\nWhile it was worked on, the user also said:\n\n{said}")
        })
    }

    /// The prompts for a project: its own, the user's, or the built-in ones.
    pub fn templates(&self, project: &Project) -> Templates {
        let own = self.data_dir.join("prompts");
        Templates::new(Path::new(&project.root_path), own)
    }

    fn templates_of(&self, asker: Asker<'_>) -> Templates {
        match asker {
            Asker::Project(project) => self.templates(project),
            Asker::Workspace(_) => Templates::of_user(self.data_dir.join("prompts")),
        }
    }

    /// Where the raw log of the next run goes.
    pub fn new_log_path(&self) -> PathBuf {
        let name = format!("{}.jsonl", new_id());
        self.data_dir.join("runs").join(name)
    }

    /// What runs Claude Code.
    pub fn runner(&self) -> &R {
        &self.runner
    }

    /// Lodestone's own folder.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// The database the runs are recorded in.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Runs the job, and once more with every reason when its answer is refused.
    async fn ask<T: Send>(
        &self,
        asker: Asker<'_>,
        job: &Job,
        values: &[(&str, &str)],
        read: impl Fn(&str) -> Result<T, Rejected> + Send + Sync,
        mut on_event: impl FnMut(PlanningEvent) + Send,
    ) -> Result<T, PlanningError> {
        let templates = self.templates_of(asker);
        // Both are read first, so that a broken one is found before any tokens are spent.
        let first = templates.load(job.template)?;
        let correct = templates.load(Template::Correct)?;

        let prompt = first.fill(values);
        let (answer, result) = self
            .try_once(asker, job, &prompt, &read, &mut on_event)
            .await?;
        let rejected = match result {
            Ok(value) => return Ok(value),
            // It is only a help, and the work goes on without it.
            Err(rejected) if job.is_only_help() => return Err(rejected.into()),
            Err(rejected) => rejected,
        };
        let again = correction(&correct, &prompt, &answer, &rejected);
        let (_, result) = self
            .try_once(asker, job, &again, &read, &mut on_event)
            .await?;
        Ok(result?)
    }

    /// One recorded run: the answer as text, and what reading it gave.
    async fn try_once<T: Send>(
        &self,
        asker: Asker<'_>,
        job: &Job,
        prompt: &str,
        read: &(impl Fn(&str) -> Result<T, Rejected> + Send + Sync),
        on_event: &mut (impl FnMut(PlanningEvent) + Send),
    ) -> Result<(String, Result<T, Rejected>), PlanningError> {
        let mut spec = self.spec(asker, job, prompt);
        let told = self.tell_library(asker, job, &mut spec).await?;
        let model = spec.model.clone().unwrap_or_default();
        let log_path = spec.log_path.as_ref().map(|p| p.display().to_string());
        let new_run = match asker {
            Asker::Project(project) => NewRecord::Project(NewRun {
                project_id: project.id.clone(),
                task_id: job.task_id.clone(),
                kind: job.kind,
                model,
                log_path,
                packet: (!job.pieces.is_empty()).then(|| packet(prompt.to_owned(), &job.pieces)),
            }),
            Asker::Workspace(workspace) => NewRecord::Workspace(NewWorkspaceRun {
                workspace_id: workspace.id.clone(),
                kind: job.kind,
                model,
                log_path,
            }),
        };
        let log = spec.log_path.clone().filter(|_| job.has_no_tools());
        let recorded = run_recorded(&self.runner, &self.store, new_run, spec, on_event).await;
        if let Some(told) = told {
            if let Err(error) = std::fs::remove_file(told) {
                tracing::warn!(%error, "the instructions of a run were not removed");
            }
        }
        if let Some(log) = log {
            hide_secrets_in(&log);
        }
        let (run, outcome) = recorded?;
        let answer = answer_text(outcome);
        let result = read(&answer);
        // A run whose answer cannot be used did not succeed, whatever Claude Code reports.
        let (status, error) = match &result {
            Ok(_) => (RunExitStatus::Success, None),
            Err(rejected) => (RunExitStatus::Failed, Some(mask(&rejected.to_string()))),
        };
        run.finish(&self.store, status, error.as_deref()).await?;
        Ok((answer, result))
    }

    /// Gives a run that plans or looks into something what the library tells every session, in a file beside its log. The
    /// caller removes it.
    async fn tell_library(
        &self,
        asker: Asker<'_>,
        job: &Job,
        spec: &mut RunSpec,
    ) -> Result<Option<PathBuf>, PlanningError> {
        let is_for = matches!(job.kind, RunKind::Plan | RunKind::Research) && !job.has_no_tools();
        let Some(log) = spec.log_path.as_ref().filter(|_| is_for) else {
            return Ok(None);
        };
        // For a workspace: what all of its projects get.
        let (workspace, project) = match asker {
            Asker::Project(project) => (&project.workspace_id, project.id.as_str()),
            Asker::Workspace(workspace) => (&workspace.id, ""),
        };
        let items = self.store.list_library(workspace).await?;
        let order = self.store.instruction_order(workspace).await?;
        // These runs read no settings, so nothing of it is there already. They open no file of the library either.
        let library = SessionLibrary::new(&items, &order, project, &[]);
        let Some(text) = library.told_alone() else {
            return Ok(None);
        };
        let place = log.with_extension(TOLD_FILE);
        if let Some(folder) = place.parent() {
            std::fs::create_dir_all(folder)
                .map_err(lodestone_files::at(folder))
                .map_err(DocumentError::from)?;
        }
        lodestone_files::write(&place, &text).map_err(DocumentError::from)?;
        spec.append_system_prompt_file = Some(place.clone());
        Ok(Some(place))
    }

    fn spec(&self, asker: Asker<'_>, job: &Job, prompt: &str) -> RunSpec {
        // Read-only, as every new spec.
        let mut spec = RunSpec::new(&job.folder, prompt);
        spec.attachments.clone_from(&job.attachments);
        spec.more_folders.clone_from(&job.others);
        if job.has_no_tools() {
            // An empty name stands for no tools at all.
            spec.tools = vec![String::new()];
        }
        if job.web {
            spec.tools.extend(WEB_TOOLS.map(Into::into));
            spec.allowed_tools = WEB_TOOLS.map(Into::into).into();
            spec.disallowed_tools = SECRET_FILES.map(Into::into).into();
        }
        // The folder of a task has copies of the user's files, and the user's own folder has the files themselves.
        let mut closed = job.closed.clone();
        if let Asker::Project(project) = asker {
            closed.push((job.folder.clone(), project.settings.copied_files.clone()));
            closed.push((job.folder.clone(), copied(&job.folder)));
        }
        for (folder, files) in &closed {
            // Two slashes begin a path from the root.
            let whole = files
                .iter()
                .map(|f| format!("Read(/{})", folder.join(f).display()));
            let here = files.iter().map(|f| format!("Read(**/{f})"));
            spec.disallowed_tools.extend(whole.chain(here));
            spec.hidden.0.extend(values_in_files(folder, files));
        }
        // The longest first: one can be a part of another.
        let hidden = &mut spec.hidden.0;
        hidden.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        hidden.dedup();
        let usual = || match asker {
            Asker::Project(project) => project.settings.model_for(job.kind),
            Asker::Workspace(workspace) => defaults_of(workspace).model_for(job.kind),
        };
        spec.model = Some(job.model.clone().unwrap_or_else(usual));
        spec.max_turns = Some(job.max_turns);
        // An empty name stands for no settings at all. A project's settings can start programs
        // (hooks, `apiKeyHelper`), whatever the tools are, and it may be a stranger's repository.
        spec.setting_sources = vec![String::new()];
        spec.json_schema = Some(job.schema.clone());
        spec.log_path = Some(self.new_log_path());
        spec
    }
}

/// Takes the secrets out of the log of a run that read what somebody dropped: they can stand in a picture, which nobody
/// could look into before. A log that cannot be cleaned is deleted.
fn hide_secrets_in(log: &Path) {
    let Ok(text) = std::fs::read(log) else { return };
    let text = String::from_utf8_lossy(&text);
    let clean = mask(&text);
    if clean == text {
        return;
    }
    if let Err(error) = std::fs::write(log, clean) {
        tracing::warn!(%error, "a log could not be cleaned, so it is deleted");
        let _ = std::fs::remove_file(log);
    }
}

/// The settings that a new project of this workspace would have.
fn defaults_of(workspace: &Workspace) -> ProjectSettings {
    serde_json::from_value(workspace.default_settings.clone()).unwrap_or_default()
}

/// What a task asks for, as text for a prompt.
pub fn task_text(task: &Task) -> String {
    let text = format!("{}\n\n{}", task.title, task.description);
    match &task.feedback {
        None => text,
        Some(words) => format!(
            "{text}\n\nAn earlier attempt was not accepted, and its changes are gone. The person who \
             looked at it says:\n\n{words}"
        ),
    }
}

/// Lines numbered from 1.
pub fn numbered(lines: &[String]) -> String {
    let lines = (1..).zip(lines).map(|(n, line)| format!("{n}. {line}"));
    lines.collect::<Vec<_>>().join("\n")
}

/// The structured answer, or else the plain text: it may hold the same JSON, and if not, the
/// reason it is refused says so.
fn answer_text(outcome: RunOutcome) -> String {
    outcome
        .structured_output
        .map(|answer| answer.to_string())
        .or(outcome.result_text)
        .unwrap_or_default()
}

fn correction(
    template: &LoadedTemplate,
    prompt: &str,
    answer: &str,
    rejected: &Rejected,
) -> String {
    let problems: Vec<_> = rejected.reasons.iter().map(|r| format!("- {r}")).collect();
    template.fill(&[
        ("prompt", prompt),
        ("answer", answer),
        ("problems", &problems.join("\n")),
    ])
}
