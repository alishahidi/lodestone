//! Prompt templates: the built-in ones from `prompts/`, and the user's own versions of them.

use std::path::{Path, PathBuf};

use lodestone_files::{self as files, FileError};

/// What Claude Code can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// How big a request is.
    Size,
    /// What must be known before planning.
    Questions,
    /// The rules, the requirements and the architecture.
    Documents,
    /// Milestones and tasks.
    Roadmap,
    /// The same again, after an answer that could not be used.
    Correct,
    /// One task of the plan.
    Task,
    /// A small request, done at once.
    Quick,
    /// The same task again, after an attempt that was refused.
    Retry,
    /// Whether a change meets its criteria.
    Review,
    /// What files are for.
    Purposes,
    /// The name of a branch, or the words of a pull request.
    GitWords,
    /// Whether a session still works on its task.
    Watch,
    /// What to make of something that was dropped into the Inbox.
    Inbox,
    /// How to bring the library in line.
    Align,
    /// What to change in the library, after the user said it.
    Wish,
    /// One change in several projects.
    Changes,
    /// The same, after the user said what should be different.
    Revise,
    /// Something that has to be found out.
    Research,
    /// Whether the result of that meets its criteria.
    ResearchReview,
    /// Whether the design of a change is good.
    DesignReview,
    /// What a request asks for.
    Understand,
    /// A request that changes nothing.
    Answer,
    /// What a prepared merge changes, and what can go wrong with it.
    Safety,
    /// The places of a merge that do not fit.
    Resolve,
    /// The rules for git that stand in a project's files.
    Facts,
    /// Some lines of a file, changed as the user says.
    Lines,
    /// A look at what is not committed yet.
    Notes,
}

impl Template {
    /// Every template.
    pub const ALL: [Self; 27] = [
        Self::Size,
        Self::Questions,
        Self::Documents,
        Self::Roadmap,
        Self::Correct,
        Self::Task,
        Self::Quick,
        Self::Retry,
        Self::Review,
        Self::Purposes,
        Self::GitWords,
        Self::Watch,
        Self::Inbox,
        Self::Align,
        Self::Wish,
        Self::Changes,
        Self::Revise,
        Self::Research,
        Self::ResearchReview,
        Self::DesignReview,
        Self::Understand,
        Self::Answer,
        Self::Safety,
        Self::Resolve,
        Self::Facts,
        Self::Lines,
        Self::Notes,
    ];

    /// Its file name, also for the user's own version.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Size => "size.md",
            Self::Questions => "questions.md",
            Self::Documents => "documents.md",
            Self::Roadmap => "roadmap.md",
            Self::Correct => "correct.md",
            Self::Task => "task.md",
            Self::Quick => "quick.md",
            Self::Retry => "retry.md",
            Self::Review => "review.md",
            Self::Purposes => "purposes.md",
            Self::GitWords => "git_words.md",
            Self::Watch => "watch.md",
            Self::Inbox => "inbox.md",
            Self::Align => "align.md",
            Self::Wish => "wish.md",
            Self::Changes => "changes.md",
            Self::Revise => "revise.md",
            Self::Research => "research.md",
            Self::ResearchReview => "research_review.md",
            Self::DesignReview => "design_review.md",
            Self::Understand => "understand.md",
            Self::Answer => "answer.md",
            Self::Safety => "safety.md",
            Self::Resolve => "resolve.md",
            Self::Facts => "facts.md",
            Self::Lines => "lines.md",
            Self::Notes => "notes.md",
        }
    }

    /// The names it must contain in double braces.
    pub fn placeholders(self) -> &'static [&'static str] {
        match self {
            Self::Size | Self::Questions => &["request"],
            Self::Documents => &["request", "answers", "documents"],
            Self::Roadmap => &["request", "size", "background"],
            Self::Correct => &["prompt", "answer", "problems"],
            Self::Task => &[
                "rules",
                "architecture",
                "task",
                "criteria",
                "scope",
                "files",
                "dependencies",
                "research",
                "links",
                "messages",
                "map",
                "checks",
            ],
            Self::Quick => &["task", "rules", "links", "messages", "checks"],
            Self::Retry => &["prompt", "base", "problems"],
            Self::Review => &["task", "criteria", "links", "messages", "checks", "change"],
            Self::Purposes => &["files"],
            Self::GitWords => &["what", "rules", "work"],
            Self::Watch => &["task", "criteria", "scope", "steps"],
            Self::Inbox | Self::Wish => &["library", "projects", "material"],
            Self::Align => &["library", "projects"],
            Self::Changes => &["request", "projects", "links"],
            Self::Revise => &["prompt", "plan", "wish"],
            Self::Research => &[
                "rules",
                "architecture",
                "task",
                "criteria",
                "files",
                "dependencies",
                "research",
                "links",
                "map",
                "problems",
            ],
            Self::ResearchReview => &["task", "criteria", "looked_at", "result"],
            Self::DesignReview => &["task", "rules", "scope", "pictures", "change"],
            Self::Understand => &["request", "correction", "state"],
            Self::Answer => &["task", "rules", "state"],
            Self::Safety => &["request", "merge", "rules", "change"],
            Self::Resolve => &["ours", "theirs", "places"],
            Self::Facts => &["files"],
            Self::Lines => &["wish", "path", "lines", "file"],
            Self::Notes => &["rules", "links", "change"],
        }
    }

    fn built_in(self) -> &'static str {
        match self {
            Self::Size => include_str!("../../../prompts/size.md"),
            Self::Questions => include_str!("../../../prompts/questions.md"),
            Self::Documents => include_str!("../../../prompts/documents.md"),
            Self::Roadmap => include_str!("../../../prompts/roadmap.md"),
            Self::Correct => include_str!("../../../prompts/correct.md"),
            Self::Task => include_str!("../../../prompts/task.md"),
            Self::Quick => include_str!("../../../prompts/quick.md"),
            Self::Retry => include_str!("../../../prompts/retry.md"),
            Self::Review => include_str!("../../../prompts/review.md"),
            Self::Purposes => include_str!("../../../prompts/purposes.md"),
            Self::GitWords => include_str!("../../../prompts/git_words.md"),
            Self::Watch => include_str!("../../../prompts/watch.md"),
            Self::Inbox => include_str!("../../../prompts/inbox.md"),
            Self::Align => include_str!("../../../prompts/align.md"),
            Self::Wish => include_str!("../../../prompts/wish.md"),
            Self::Changes => include_str!("../../../prompts/changes.md"),
            Self::Revise => include_str!("../../../prompts/revise.md"),
            Self::Research => include_str!("../../../prompts/research.md"),
            Self::ResearchReview => include_str!("../../../prompts/research_review.md"),
            Self::DesignReview => include_str!("../../../prompts/design_review.md"),
            Self::Understand => include_str!("../../../prompts/understand.md"),
            Self::Answer => include_str!("../../../prompts/answer.md"),
            Self::Safety => include_str!("../../../prompts/safety.md"),
            Self::Resolve => include_str!("../../../prompts/resolve.md"),
            Self::Facts => include_str!("../../../prompts/facts.md"),
            Self::Lines => include_str!("../../../prompts/lines.md"),
            Self::Notes => include_str!("../../../prompts/notes.md"),
        }
    }
}

/// A user's template that cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    /// The file is there but cannot be read.
    #[error(transparent)]
    File(#[from] FileError),
    /// A placeholder is not in the text, so the run would not know its task.
    #[error("The prompt {} does not contain {{{{{name}}}}}.", .path.display())]
    Missing {
        /// The file.
        path: PathBuf,
        /// The placeholder.
        name: &'static str,
    },
    /// A placeholder that nothing fills in, most often a misspelled one.
    #[error("The prompt {} contains {{{{{name}}}}}, which Lodestone does not know.", .path.display())]
    Unknown {
        /// The file.
        path: PathBuf,
        /// The placeholder.
        name: String,
    },
}

/// Where a project keeps its own prompts.
const PROJECT_PROMPTS: [&str; 2] = [".lodestone", "prompts"];

/// Finds templates: the project's own version first, then the user's, then the built-in one.
#[derive(Debug, Clone)]
pub struct Templates {
    /// `None` for a run that belongs to no project.
    project: Option<PathBuf>,
    user: PathBuf,
}

impl Templates {
    /// Looks in the project at `project`, and in the user's own folder `user`.
    pub fn new(project: &Path, user: PathBuf) -> Self {
        Self {
            project: Some(project.to_owned()),
            user,
        }
    }

    /// Looks only in the user's own folder `user`.
    pub fn of_user(user: PathBuf) -> Self {
        Self {
            project: None,
            user,
        }
    }

    /// Reads a template and checks its placeholders.
    pub fn load(&self, template: Template) -> Result<LoadedTemplate, TemplateError> {
        let own = match &self.project {
            Some(project) => files::folder(project, &PROJECT_PROMPTS, false)?,
            None => None,
        };
        if let Some(folder) = own {
            let path = folder.join(template.file_name());
            if let Some(text) = files::read(&path)? {
                return checked(template, path, text);
            }
        }
        let path = self.user.join(template.file_name());
        if let Some(text) = files::read_own(&path)? {
            return checked(template, path, text);
        }
        Ok(LoadedTemplate {
            text: template.built_in().to_owned(),
        })
    }
}

fn checked(
    template: Template,
    path: PathBuf,
    text: String,
) -> Result<LoadedTemplate, TemplateError> {
    let known = template.placeholders();
    let used: Vec<&str> = parts(&text)
        .filter_map(|part| match part {
            Part::Placeholder(name) => Some(name),
            Part::Text(_) => None,
        })
        .collect();
    if let Some(name) = used.iter().find(|name| !known.contains(name)) {
        let name = (*name).to_owned();
        return Err(TemplateError::Unknown { path, name });
    }
    if let Some(name) = known.iter().find(|name| !used.contains(name)) {
        return Err(TemplateError::Missing { path, name });
    }
    Ok(LoadedTemplate { text })
}

/// A template that is ready to be filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTemplate {
    text: String,
}

impl LoadedTemplate {
    /// Puts the values in. Braces inside a value stay as they are, so a request can never pull in
    /// another value. A placeholder without a value stays visible.
    pub fn fill(&self, values: &[(&str, &str)]) -> String {
        parts(&self.text)
            .map(|part| match part {
                Part::Text(text) => text.to_owned(),
                Part::Placeholder(name) => values
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or_else(|| format!("{{{{{name}}}}}"), |(_, v)| (*v).to_owned()),
            })
            .collect()
    }
}

enum Part<'a> {
    Text(&'a str),
    /// A name of small letters in double braces.
    Placeholder(&'a str),
}

/// Splits a template. Braces around anything but a name are ordinary text.
fn parts(text: &str) -> impl Iterator<Item = Part<'_>> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        if let Some((name, after)) = placeholder(rest) {
            rest = after;
            return Some(Part::Placeholder(name));
        }
        let end = rest
            .match_indices("{{")
            .map(|(at, _)| at)
            .find(|at| *at > 0 && placeholder(&rest[*at..]).is_some())
            .unwrap_or(rest.len());
        let (plain, after) = rest.split_at(end);
        rest = after;
        Some(Part::Text(plain))
    })
}

/// The placeholder that `text` starts with, and what follows it.
fn placeholder(text: &str) -> Option<(&str, &str)> {
    let (name, after) = text.strip_prefix("{{")?.split_once("}}")?;
    let is_name = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    is_name.then_some((name, after))
}
