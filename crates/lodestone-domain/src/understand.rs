//! What a request asks for, as a model reads it and Lodestone checks it. The answer is made of steps, so one request can ask
//! for a change and for what comes after it. Steps of git are only shown: the user clicks them.

use serde::{Deserialize, Serialize};

use crate::enums::ParseEnumError;

string_enum! {
    /// What sort of work a request is.
    pub enum WorkKind {
        /// Something new, or something that is made different.
        Feature => "feature",
        /// Something that is wrong is made right.
        Fix => "fix",
        /// Only words about the project. No file changes.
        Report => "report",
        /// Only an opinion about code or a change. No file changes.
        Review => "review",
        /// Only the cause of something. No file changes.
        Investigate => "investigate",
        /// What is in the folder is committed, and nothing else.
        Commit => "commit",
        /// Others are asked to take in a branch, and nothing else.
        PullRequest => "pull_request",
        /// The newest commits of the remote or of another branch come in.
        Pull => "pull",
        /// One branch goes into another one.
        Merge => "merge",
        /// Two sides that do not fit are joined.
        Conflicts => "conflicts",
    }
}

impl WorkKind {
    /// Whether it ends with words, and no file changes.
    pub fn is_only_words(self) -> bool {
        matches!(self, Self::Report | Self::Review | Self::Investigate)
    }

    /// Whether files are changed by a session.
    pub fn is_change(self) -> bool {
        matches!(self, Self::Feature | Self::Fix)
    }
}

string_enum! {
    /// One building block of a request.
    pub enum AskedStep {
        /// Claude Code reads and answers. Nothing changes.
        Answer => "answer",
        /// Claude Code changes files.
        Change => "change",
        /// The newest commits come into the branch that is checked out.
        Get => "get",
        /// A branch is merged into another one.
        Merge => "merge",
        /// The project's own commands check it. Nothing changes.
        Test => "test",
        /// The changes are committed.
        Commit => "commit",
        /// The branch is pushed.
        Push => "push",
        /// Others are asked to take the branch in.
        PullRequest => "pull_request",
    }
}

string_enum! {
    /// Where the work of a request goes.
    pub enum AskedPlace {
        /// The branch that is checked out.
        Current => "current",
        /// A new branch.
        New => "new",
        /// Another branch that the request names.
        Named => "named",
    }
}

/// One step of what was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// What it does.
    pub step: AskedStep,
    /// The same in a few simple words, in the language of the request.
    pub words: String,
    /// The words of the request that ask for it, copied exactly.
    pub quote: String,
    /// The other branch, for get, merge and pull_request when the request names one. Else null.
    pub branch: Option<String>,
}

/// Another project that a request needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AskedProject {
    /// Its name, as it stands in the list of other projects.
    pub name: String,
    /// The request wants files changed there. False when it is only read.
    pub changes: bool,
    /// Why the request needs it, in one short sentence in the language of the request.
    pub why: String,
}

/// A document that a request asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AskedDocument {
    /// Its title, in the language of the request.
    pub title: String,
    /// The words of the request that ask for it, copied exactly.
    pub quote: String,
}

/// What makes a good prompt of rough words. Nothing here is a fact that nobody said: what was filled in is `assumed`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Brief {
    /// What somebody can check when the work is over, at most six short points in the language of the request. Empty for a
    /// question.
    #[serde(default)]
    pub done_when: Vec<String>,
    /// What a session could easily add and nobody asked for, at most three short points. Often empty.
    #[serde(default)]
    pub not_in_it: Vec<String>,
    /// What the request does not say and you filled in, at most three short points. Often empty.
    #[serde(default)]
    pub assumed: Vec<String>,
}

/// Most points of one part of a brief.
const MAX_POINTS: usize = 6;

/// What there is to choose from. A name that is not here was made up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    /// The branches of the project.
    pub branches: Vec<String>,
    /// The other projects, by name.
    pub projects: Vec<String>,
    /// What the library has for the project, by name.
    pub items: Vec<String>,
}

/// What a request asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Understood {
    /// What sort of work it mainly is.
    pub kind: WorkKind,
    /// The steps, in order. Only what the request asks for.
    pub steps: Vec<Asked>,
    /// Where the work goes.
    pub place: AskedPlace,
    /// The branch, when `place` is named. Else null.
    pub branch: Option<String>,
    /// What the user has at the end, in one short sentence in the language of the request.
    pub gives: String,
    /// One short question, only when it is unclear what is wanted and the answer changes the steps. Else null.
    pub question: Option<String>,
    /// Other projects that the request needs. Empty when it is only about this one.
    #[serde(default)]
    pub projects: Vec<AskedProject>,
    /// Names of the skills, agents, commands and servers of the list that fit this request. Empty when none does.
    #[serde(default)]
    pub uses: Vec<String>,
    /// The document that the request asks for. Null when it asks for none.
    #[serde(default)]
    pub document: Option<AskedDocument>,
    /// What makes a good prompt of the request.
    #[serde(default)]
    pub brief: Brief,
}

impl Understood {
    /// The same without projects and items that were not `given`. They only help, so one that was made up is no reason to ask
    /// again.
    pub fn only(mut self, given: &Given) -> Self {
        self.projects.retain(|p| given.projects.contains(&p.name));
        self.uses.retain(|name| given.items.contains(name));
        let brief = &mut self.brief;
        for part in [
            &mut brief.done_when,
            &mut brief.not_in_it,
            &mut brief.assumed,
        ] {
            part.retain(|point| !point.trim().is_empty());
            part.truncate(MAX_POINTS);
        }
        self
    }

    /// The same answer in the one form that Lodestone uses. A model says the same thing in several ways.
    pub fn tidy(mut self) -> Self {
        let has = |all: &[Asked], step: AskedStep| all.iter().any(|s| s.step == step);
        let joins = has(&self.steps, AskedStep::Get) || has(&self.steps, AskedStep::Merge);
        if self.kind == WorkKind::Conflicts && joins {
            // The user decides the places of the merge itself. No session changes files for it.
            self.steps.retain(|s| s.step != AskedStep::Change);
        }
        // One session gives one answer.
        let mut steps: Vec<Asked> = Vec::new();
        for asked in self.steps {
            match steps.iter_mut().find(|s| s.step == AskedStep::Answer) {
                Some(first) if asked.step == AskedStep::Answer => {
                    first.words = format!("{} {}", first.words, asked.words);
                }
                _ => steps.push(asked),
            }
        }
        self.steps = steps;
        // "Merge staging into fix/x" works on fix/x, also when another branch is checked out.
        let gets_elsewhere = has(&self.steps, AskedStep::Get)
            && self.branch.is_some()
            && !self.steps.iter().any(|s| s.branch == self.branch);
        if !has(&self.steps, AskedStep::Change) && !gets_elsewhere && !self.steps.is_empty() {
            // Nothing is worked on, so there is no place for it. A step names its own branch.
            self.place = AskedPlace::Current;
            self.branch = None;
        }
        self
    }
}

/// Words that forbid every change.
const NO_CHANGE: [&str; 13] = [
    "change nothing",
    "don't change anything",
    "do not change anything",
    "don't change any",
    "do not change any",
    "don't change the code",
    "do not change the code",
    "don't touch the code",
    "without changing anything",
    "no code changes",
    "چیزی را تغییر نده",
    "چیزی رو تغییر نده",
    "کد را تغییر نده",
];

/// The same text without differences that say nothing: spaces, capital letters and the sort of apostrophe.
fn plain(text: &str) -> String {
    let text = text.to_lowercase().replace('’', "'");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether the request itself says that no file may change.
pub fn forbids_change(request: &str) -> bool {
    let request = plain(request);
    NO_CHANGE.iter().any(|words| request.contains(words))
}

/// What is wrong with such an answer. `correction` is what the user said about the one before, and counts more than the
/// `request`. `given` is what there is to choose from. Empty when the answer can be used.
pub fn check_understood(
    answer: &Understood,
    request: &str,
    correction: &str,
    given: &Given,
) -> Vec<String> {
    let mut problems = Vec::new();
    let asks = answer.question.is_some();
    if answer.steps.is_empty() && !asks && answer.document.is_none() {
        problems.push("There is no step and no question.".to_owned());
    }
    if answer
        .question
        .as_ref()
        .is_some_and(|q| q.trim().is_empty())
    {
        problems.push("The question is empty. Use null when there is none.".to_owned());
    }
    if answer.gives.trim().is_empty() {
        problems.push("`gives` is empty.".to_owned());
    }
    let said = plain(&[request, correction].join("\n"));
    let last = match correction.trim().is_empty() {
        true => request,
        false => correction,
    };
    for asked in &answer.steps {
        let step = asked.step;
        let quote = plain(&asked.quote);
        if quote.is_empty() || !said.contains(&quote) {
            problems.push(format!(
                "The quote of the step {step} is not in the request: \"{}\". Copy words of the request, or leave the step out.",
                asked.quote
            ));
        }
        if asked.words.trim().is_empty() {
            problems.push(format!("The step {step} has no words."));
        }
    }
    if let Some(document) = &answer.document {
        let quote = plain(&document.quote);
        if quote.is_empty() || !said.contains(&quote) {
            problems.push(format!(
                "The quote of the document is not in the request: \"{}\". Copy words of the request, or use null.",
                document.quote
            ));
        }
        if document.title.trim().is_empty() {
            problems.push("The document has no title.".to_owned());
        }
    }
    let named = answer.steps.iter().filter_map(|s| s.branch.as_ref());
    for name in named.chain(&answer.branch) {
        if !given.branches.contains(name) {
            problems.push(format!(
                "There is no branch \"{name}\". Use one of the branches that were given, or ask."
            ));
        }
    }
    if (answer.place == AskedPlace::Named) != answer.branch.is_some() {
        problems.push("`branch` is there exactly when `place` is named.".to_owned());
    }
    let has = |step: AskedStep| answer.steps.iter().any(|s| s.step == step);
    if has(AskedStep::Change) && (answer.kind.is_only_words() || forbids_change(last)) {
        problems.push("This request changes no files, so it has no step change.".to_owned());
    }
    let writes = answer.document.is_some();
    if answer.kind.is_only_words() && !has(AskedStep::Answer) && !asks && !writes {
        problems.push(format!(
            "Work of the kind {} needs the step answer.",
            answer.kind
        ));
    }
    if answer.kind.is_change() && !has(AskedStep::Change) && !asks && !writes {
        problems.push(format!(
            "Work of the kind {} needs the step change.",
            answer.kind
        ));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(kind: WorkKind, step: AskedStep, quote: &str) -> Understood {
        Understood {
            kind,
            steps: vec![Asked {
                step,
                words: "It does it".into(),
                quote: quote.into(),
                branch: None,
            }],
            place: AskedPlace::Current,
            branch: None,
            gives: "A result".into(),
            question: None,
            projects: Vec::new(),
            uses: Vec::new(),
            document: None,
            brief: Brief::default(),
        }
    }

    #[test]
    fn the_same_thing_said_in_another_way_has_one_form() {
        // The real Claude Code answered so.
        let mut told = answer(WorkKind::Report, AskedStep::Answer, "tell me");
        told.steps.push(told.steps[0].clone());
        assert_eq!(told.tidy().steps.len(), 1);
        let mut merge = answer(WorkKind::Merge, AskedStep::Merge, "into main");
        merge.steps[0].branch = Some("main".into());
        let right = merge.clone();
        (merge.place, merge.branch) = (AskedPlace::Named, Some("main".into()));
        assert_eq!(merge.tidy(), right);
        let mut clash = answer(WorkKind::Conflicts, AskedStep::Get, "staging");
        let right = clash.clone();
        let mut change = right.steps[0].clone();
        change.step = AskedStep::Change;
        clash.steps.push(change);
        assert_eq!(clash.tidy(), right);
        // So does a branch that gets another one.
        let mut into = answer(
            WorkKind::Pull,
            AskedStep::Get,
            "merge staging into fix/rounding",
        );
        into.steps[0].branch = Some("staging".into());
        (into.place, into.branch) = (AskedPlace::Named, Some("fix/rounding".into()));
        assert_eq!(into.clone().tidy(), into);
        // Work on another branch keeps its place.
        let mut there = answer(WorkKind::Fix, AskedStep::Change, "round");
        (there.place, there.branch) = (AskedPlace::Named, Some("fix/rounding".into()));
        assert_eq!(there.clone().tidy(), there);
    }

    #[test]
    fn an_answer_that_the_request_does_not_carry_is_refused() {
        let given = Given {
            branches: vec!["staging".into()],
            ..Given::default()
        };
        let problems = |a: &Understood, said: &str| check_understood(a, said, "", &given).len();
        let fine = answer(WorkKind::Fix, AskedStep::Change, "Fix  the total");
        assert_eq!(problems(&fine, "please fix the total"), 0);
        // Nobody asked for a push.
        let made_up = answer(WorkKind::Fix, AskedStep::Push, "and push it");
        assert!(problems(&made_up, "please fix the total") > 0);
        let mut named = answer(WorkKind::Merge, AskedStep::Merge, "merge");
        named.steps[0].branch = Some("stagin".into());
        assert_eq!(problems(&named, "merge stagin"), 1);
        // No session may change files for a request that forbids it.
        let forbidden = "Fix the total? Only tell me, don’t change anything";
        assert!(problems(&fine, forbidden) > 0);
        let words = answer(WorkKind::Review, AskedStep::Change, "review");
        assert!(problems(&words, "review it") > 0);
        // A document needs words that ask for it.
        let mut written = fine.clone();
        written.document = Some(AskedDocument {
            title: "The total".into(),
            quote: "and write it down".into(),
        });
        assert_eq!(problems(&written, "Fix the total and write it down"), 0);
        assert_eq!(problems(&written, "Fix the total"), 1);
    }

    #[test]
    fn a_project_or_skill_that_was_made_up_is_left_out() {
        let mut found = answer(WorkKind::Fix, AskedStep::Change, "fix");
        let project = |name: &str| AskedProject {
            name: name.into(),
            changes: false,
            why: "It has the settings.".into(),
        };
        found.projects = vec![project("billing-config"), project("billing-secrets")];
        found.uses = vec!["reviewer".into(), "magic".into()];
        let given = Given {
            branches: Vec::new(),
            projects: vec!["billing-config".into()],
            items: vec!["reviewer".into()],
        };
        let only = found.only(&given);
        assert_eq!(only.projects, [project("billing-config")]);
        assert_eq!(only.uses, ["reviewer"]);
    }

    #[test]
    fn an_answer_from_before_other_projects_were_known_is_still_read() {
        let old = r#"{"kind":"fix","steps":[],"place":"current","branch":null,"gives":"It works.","question":"What?"}"#;
        let read: Understood = serde_json::from_str(old).unwrap();
        assert!(read.projects.is_empty() && read.document.is_none());
    }
}
