//! A request that is worked through step by step, and what each step found. What a merge brings is counted by git; no model
//! says it. A result never promises that something is safe: it says what was looked at, and what was not.

use serde::{Deserialize, Serialize};

use crate::branches::BranchChoice;
use crate::entities::{Id, Timestamp};
use crate::enums::{ParseEnumError, TaskWay};
use crate::understand::{AskedStep, Understood};
use crate::verify::{Check, CheckKind, CheckStatus};

string_enum! {
    /// What a step of a request does.
    pub enum StepKind {
        /// A merge is made on no branch.
        Prepare => "prepare",
        /// Git counts what the merge brings.
        Changes => "changes",
        /// Claude Code looks for what can go wrong, and answers.
        Safe => "safe",
        /// Rules compare what the merge needs with what linked projects have.
        Fits => "fits",
        /// The project's own commands run.
        Test => "test",
        /// The branch gets the merge.
        Land => "land",
        /// Claude Code reads and answers.
        Answer => "answer",
        /// Claude Code changes files.
        Change => "change",
        /// A plan is written, and the user approves it.
        Plan => "plan",
        /// Claude Code writes a document about it.
        Document => "document",
        /// The user commits.
        Commit => "commit",
        /// The user pushes.
        Push => "push",
        /// The user asks others to take the branch in.
        PullRequest => "pull_request",
    }
}

impl StepKind {
    /// Whether only the user does it, with a click of its own.
    pub fn is_users(self) -> bool {
        matches!(self, Self::Commit | Self::Push | Self::PullRequest)
    }
}

string_enum! {
    /// How far a step is.
    #[derive(Default)]
    pub enum StepState {
        /// It comes later.
        #[default]
        Waiting => "waiting",
        /// It goes on now.
        Running => "running",
        /// The user has to do or decide something.
        NeedsYou => "needs_you",
        /// It ended well.
        Done => "done",
        /// It found something wrong, or could not be done.
        Failed => "failed",
        /// It was left out.
        Skipped => "skipped",
    }
}

string_enum! {
    /// How far a request is.
    pub enum WalkState {
        /// Lodestone works on it.
        Running => "running",
        /// It waits for the user.
        NeedsYou => "needs_you",
        /// The user stopped it, or Lodestone was closed. It can go on.
        Stopped => "stopped",
        /// Every step is over.
        Done => "done",
    }
}

string_enum! {
    /// What to make of a merge.
    pub enum Verdict {
        /// Nothing speaks against it.
        Ready => "ready",
        /// Somebody should look at something first.
        Look => "look",
        /// Something is wrong.
        NotReady => "not_ready",
    }
}

string_enum! {
    /// Whether another project has what a merge needs.
    pub enum FitState {
        /// It is there.
        Has => "has",
        /// It is not there.
        Missing => "missing",
        /// The files do not say it for sure.
        Unclear => "unclear",
    }
}

/// A setting or a route that a merge needs from a linked project. It never holds a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Fit {
    /// The linked project.
    pub project_id: Id,
    /// Its name.
    pub project: String,
    /// The setting or the route, as the project writes it.
    pub name: String,
    /// Whether it is there.
    pub state: FitState,
    /// Where the project needs it: a file with its line.
    pub place: String,
    /// Where the linked project has it.
    pub there: Option<String>,
    /// The same as a sentence for the user.
    pub words: String,
}

/// Another project that belongs to a request. Only a merge reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LinkedProject {
    /// Its id.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// Why it is read.
    pub why: String,
    /// It keeps settings for this project. Its files can hold secrets, so only rules read them, and no session does.
    #[serde(default)]
    pub keeps_settings: bool,
    /// It should be changed too. Nothing does that from here.
    #[serde(default)]
    pub changes: bool,
}

/// A linked project that was not looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Unread {
    /// Its name.
    pub project: String,
    /// The reason, as a sentence for the user.
    pub words: String,
}

/// Something that can go wrong with a merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Risk {
    /// It must be put right before the merge.
    pub is_serious: bool,
    /// What goes wrong and for whom, in one or two short sentences in the language of the request.
    pub words: String,
    /// The file it is about, as it stands in the change. Null when it is about none.
    pub file: Option<String>,
}

/// What Claude Code says about a prepared merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SafetyAnswer {
    /// The answer to the request as Markdown, in its language: what the merge changes, for people. At most 24,000 characters.
    pub text: String,
    /// What can go wrong, the worst first. Empty when nothing was found.
    pub risks: Vec<Risk>,
    /// What was not looked at or cannot be known from the files, each in one short sentence.
    pub not_checked: Vec<String>,
}

/// Most characters of such an answer.
const MAX_TEXT: usize = 24_000;

/// What is wrong with such an answer. Empty when it can be used.
pub fn check_safety(answer: &SafetyAnswer, files: &[BroughtFile]) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.text.trim().is_empty() {
        problems.push("`text` is empty.".to_owned());
    }
    if answer.text.chars().count() > MAX_TEXT {
        problems.push(format!("`text` is longer than {MAX_TEXT} characters."));
    }
    if answer.risks.iter().any(|r| r.words.trim().is_empty()) {
        problems.push("A risk has no words.".to_owned());
    }
    for file in answer.risks.iter().filter_map(|r| r.file.as_ref()) {
        if !files.iter().any(|f| f.path == *file) {
            problems.push(format!(
                "The merge does not change \"{file}\". Use a path of the change, or null."
            ));
        }
    }
    problems
}

/// One step of a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WalkStep {
    /// What it does.
    pub kind: StepKind,
    /// How far it is.
    pub state: StepState,
    /// The words of the request for it. Empty for a step that Lodestone added.
    pub words: String,
    /// What came of it, or what the user has to do, in one or two sentences.
    pub note: Option<String>,
    /// The run of Claude Code. Its log is found by it.
    pub run_id: Option<String>,
    /// The task that does it.
    pub task_id: Option<String>,
    /// What the project's commands said.
    pub checks: Vec<Check>,
    /// What the merge changes.
    pub files: Vec<BroughtFile>,
    /// How many commits it brings.
    pub commits: u32,
    /// What Claude Code said about it.
    pub safety: Option<SafetyAnswer>,
    /// What linked projects have of what the merge needs, what is missing first.
    #[serde(default)]
    pub fits: Vec<Fit>,
    /// The document that it writes, as a path of the project.
    #[serde(default)]
    pub document: Option<String>,
    /// The linked projects that it could not look at.
    #[serde(default)]
    pub unread: Vec<Unread>,
    /// Whether the user said yes to a change that waits for it. `None` as long as it was not asked.
    #[serde(default)]
    pub agreed: Option<bool>,
}

impl WalkStep {
    /// A step that comes later.
    pub fn new(kind: StepKind, words: &str) -> Self {
        Self {
            kind,
            state: StepState::Waiting,
            words: words.to_owned(),
            note: None,
            run_id: None,
            task_id: None,
            checks: Vec::new(),
            files: Vec::new(),
            commits: 0,
            safety: None,
            fits: Vec::new(),
            document: None,
            unread: Vec::new(),
            agreed: None,
        }
    }

    /// Whether nothing of it is left to do. Commands that ran and failed are over too: what follows from it is another step.
    pub fn is_over(&self) -> bool {
        match self.state {
            StepState::Done | StepState::Skipped => true,
            StepState::Failed => !self.checks.is_empty(),
            _ => false,
        }
    }
}

/// The merge of a request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WalkMerge {
    /// The branch that is brought in.
    pub from: String,
    /// The remote that has it newest. `None` for the branch of this computer.
    pub remote: Option<String>,
    /// The branch that gets it.
    pub into: String,
    /// Where that one ended when the merge was made. Empty until then.
    pub ours: String,
    /// The merge itself, on no branch. Empty until it is made, and when there is nothing to bring in.
    pub commit: String,
    /// The merge stands still because of the remote, and can go on with what is on this computer.
    #[serde(default)]
    pub can_use_here: bool,
    /// The user said to take only what is on this computer. The remote is not asked.
    #[serde(default)]
    pub only_here: bool,
}

/// A question about a request, and its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WalkTalk {
    /// What the user asked.
    pub question: String,
    /// The answer as Markdown.
    pub answer: String,
    /// How many steps were over when it was asked. It stands after them. `None` for one that was asked before this was noted.
    #[serde(default)]
    pub at: Option<u32>,
}

/// A request that is worked through step by step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Walk {
    /// Its id.
    pub id: String,
    /// The project.
    pub project_id: String,
    /// The words of the user.
    pub request: String,
    /// How far it is.
    pub state: WalkState,
    /// Its steps, in order.
    pub steps: Vec<WalkStep>,
    /// The merge, when it has one.
    pub merge: Option<WalkMerge>,
    /// How the step works that changes files.
    pub way: TaskWay,
    /// The branch that the user chose for it, until it begins.
    pub branch: Option<BranchChoice>,
    /// What the user asked about it since.
    pub talk: Vec<WalkTalk>,
    /// The projects that belong to it too. Only its merge reads them.
    #[serde(default)]
    pub linked: Vec<LinkedProject>,
    /// Its merge always waits for a click of its own, also when nothing speaks against it.
    #[serde(default)]
    pub waits: bool,
    /// The first message of the talk that it belongs to. `None` when it is that one itself. Those of one talk follow each other in
    /// the order in which they were made.
    #[serde(default)]
    pub thread: Option<Id>,
    /// The message after which this talk took another way. What came before it belongs to this talk too, and the other talk stays
    /// as it is. Only the first message of a talk has it.
    #[serde(default)]
    pub after: Option<Id>,
    /// When it was made.
    pub created_at: Timestamp,
    /// When something last happened.
    pub updated_at: Timestamp,
}

/// The steps that Lodestone makes of what was asked for, and the merge among them. `here` is the branch that is checked out.
/// Fails with a sentence for the user.
pub fn steps_of(
    asked: &Understood,
    here: Option<&str>,
) -> Result<(Vec<WalkStep>, Option<WalkMerge>), String> {
    let has = |step: AskedStep| asked.steps.iter().any(|s| s.step == step);
    let joins = |step: AskedStep| matches!(step, AskedStep::Get | AskedStep::Merge);
    if asked.steps.iter().filter(|s| joins(s.step)).count() > 1 {
        return Err("One request can do one merge. Ask for the other one after it.".into());
    }
    let joined = asked.steps.iter().position(|s| joins(s.step));
    // A question or a test is about the merge, unless files are changed between the two. What comes before the merge is about a
    // change that stands before it.
    let is_about_merge = |at: usize| {
        joined.is_some_and(|merge| {
            let from = if at < merge { 0 } else { merge };
            let between = &asked.steps[from..at.max(merge)];
            !between.iter().any(|s| s.step == AskedStep::Change)
        })
    };
    let words_of = |step: AskedStep| {
        let mut all = asked.steps.iter().enumerate();
        let found = all.find(|(at, s)| s.step == step && is_about_merge(*at));
        found.map_or("", |(_, s)| s.words.as_str())
    };
    let (mut steps, mut merge) = (Vec::new(), None);
    for (at, one) in asked.steps.iter().enumerate() {
        match one.step {
            AskedStep::Get | AskedStep::Merge => {
                merge = Some(merge_of(asked, one.step, one.branch.as_deref(), here)?);
                steps.push(WalkStep::new(StepKind::Prepare, &one.words));
                steps.push(WalkStep::new(StepKind::Changes, ""));
                // Before the look, which is told what the rules found.
                if !asked.projects.is_empty() {
                    steps.push(WalkStep::new(StepKind::Fits, ""));
                }
                // Who asks for words gets the look, wherever they stand: a merge must not land without it by accident.
                if has(AskedStep::Answer) {
                    let words = words_of(AskedStep::Answer);
                    steps.push(WalkStep::new(StepKind::Safe, words));
                }
                let words = words_of(AskedStep::Test);
                steps.push(WalkStep::new(StepKind::Test, words));
                steps.push(WalkStep::new(StepKind::Land, ""));
            }
            AskedStep::Answer | AskedStep::Test if is_about_merge(at) => {}
            AskedStep::Answer => steps.push(WalkStep::new(StepKind::Answer, &one.words)),
            AskedStep::Test => steps.push(WalkStep::new(StepKind::Test, &one.words)),
            AskedStep::Change => steps.push(WalkStep::new(StepKind::Change, &one.words)),
            AskedStep::Commit => steps.push(WalkStep::new(StepKind::Commit, &one.words)),
            AskedStep::Push => steps.push(WalkStep::new(StepKind::Push, &one.words)),
            AskedStep::PullRequest => {
                steps.push(WalkStep::new(StepKind::PullRequest, &one.words));
            }
        }
    }
    if let Some(document) = &asked.document {
        // It tells how everything else ended. Only what the user clicks comes after it.
        let last = steps.iter().rposition(|s| !s.kind.is_users());
        let at = last.map_or(0, |at| at + 1);
        steps.insert(at, WalkStep::new(StepKind::Document, &document.title));
    }
    match steps.is_empty() {
        true => Err("Nothing is asked for yet.".into()),
        false => Ok((steps, merge)),
    }
}

fn merge_of(
    asked: &Understood,
    step: AskedStep,
    other: Option<&str>,
    here: Option<&str>,
) -> Result<WalkMerge, String> {
    let own = asked.branch.as_deref().or(here);
    let own = own.ok_or("No branch is checked out in your folder.")?;
    let (from, into) = match (step, other) {
        // Without a name it is the same branch of the remote.
        (AskedStep::Get, other) => (other.unwrap_or(own), own),
        (_, Some(other)) => (own, other),
        (_, None) => return Err("Say which branch gets the merge.".into()),
    };
    if from == into && step != AskedStep::Get {
        return Err("A branch cannot be merged into itself.".into());
    }
    Ok(WalkMerge {
        from: from.to_owned(),
        remote: None,
        into: into.to_owned(),
        ours: String::new(),
        commit: String::new(),
        can_use_here: false,
        only_here: false,
    })
}

/// What to say of commands that did not test anything.
fn not_tested(checks: &[Check]) -> &'static str {
    match checks.iter().any(|c| c.status == CheckStatus::Passed) {
        true => "It was built, but not tested.",
        false => "It was not tested.",
    }
}

impl Walk {
    /// The step that is next, or where it stands.
    pub fn current(&self) -> Option<usize> {
        self.steps.iter().position(|s| !s.is_over())
    }

    /// Why a change does not begin by itself: an answer or a test stands before it, and the user may want something else now.
    /// `None` when it can begin. A test that failed is no reason, because the change is there to correct that.
    pub fn asks_first(&self, at: usize) -> Option<String> {
        let step = self.steps.get(at)?;
        if step.kind != StepKind::Change || step.agreed == Some(true) || step.task_id.is_some() {
            return None;
        }
        // What stands before an earlier change was about that one, unless it was left out.
        let is_made = |s: &WalkStep| s.kind == StepKind::Change && s.state != StepState::Skipped;
        let first = self.steps[..at].iter().rposition(is_made);
        let first = first.map_or(0, |n| n + 1);
        // An answer about a merge is the look at it. One that nobody asked for has no words.
        let is_answer = |s: &WalkStep| match s.kind {
            StepKind::Answer => true,
            StepKind::Safe => !s.words.is_empty(),
            _ => false,
        };
        let is_answered = self.steps[first..at]
            .iter()
            .any(|s| is_answer(s) && s.state == StepState::Done);
        // The test of a merge is about the merge.
        let is_own_test =
            |n: &usize| self.steps[*n].kind == StepKind::Test && !self.is_in_merge(*n);
        let test = (first..at).rev().find(is_own_test).map(|n| &self.steps[n]);
        let is_passed = |c: &Check| c.kind == CheckKind::Test && c.status == CheckStatus::Passed;
        let tested = test.filter(|s| s.state != StepState::Failed).map(|s| {
            match s.checks.iter().any(is_passed) {
                true => "The tests passed.",
                false => not_tested(&s.checks),
            }
        });
        let answered = is_answered.then_some("The answer is above.");
        let known: Vec<&str> = tested.into_iter().chain(answered).collect();
        (!known.is_empty()).then(|| format!("{} Shall this change still be made?", known.join(" ")))
    }

    /// Takes a yes of the user for the step where the request stands now, and for no other one: a change that waits for it, or the
    /// end of a merge. Says whether it is for the merge.
    pub fn agree(&mut self) -> bool {
        let Some(at) = self.current() else {
            return false;
        };
        let step = &mut self.steps[at];
        if step.agreed == Some(false) {
            step.agreed = Some(true);
        }
        step.kind == StepKind::Land
    }

    /// Leaves out every step of the merge that is not over, because there is nothing to merge or the user does not want it.
    pub fn leave_out_merge(&mut self) {
        for at in 0..self.steps.len() {
            if self.is_in_merge(at) && !self.steps[at].is_over() {
                self.steps[at].state = StepState::Skipped;
            }
        }
    }

    /// Leaves out only the end of a merge that the branch has already. What asks about it is still answered.
    pub fn leave_out_landing(&mut self, why: &str) {
        if let Some(step) = self.steps.iter_mut().find(|s| s.kind == StepKind::Land) {
            step.state = StepState::Skipped;
            step.note = Some(why.to_owned());
        }
    }

    /// Whether a step belongs to the merge: it stands between its beginning and its end.
    pub fn is_in_merge(&self, at: usize) -> bool {
        let find = |kind: StepKind| self.steps.iter().position(|s| s.kind == kind);
        let ends = find(StepKind::Prepare).zip(find(StepKind::Land));
        ends.is_some_and(|(first, last)| (first..=last).contains(&at))
    }

    /// How many of its steps are over.
    pub fn steps_over(&self) -> usize {
        self.steps.iter().filter(|s| s.is_over()).count()
    }

    /// Leaves out one look at the merge that cannot be done now, and nothing else. The merge then waits for the user. Says whether
    /// it stands at such a step.
    pub fn skip_look(&mut self) -> bool {
        let looks = [StepKind::Fits, StepKind::Safe, StepKind::Test];
        let at = self.current().filter(|at| self.is_in_merge(*at));
        let Some(at) = at.filter(|at| looks.contains(&self.steps[*at].kind)) else {
            return false;
        };
        self.steps[at].state = StepState::Skipped;
        self.steps[at].note = Some("You went on without it.".into());
        true
    }

    /// Lets a step that is over run once more, with what comes after it in the merge. The merge itself stays as it was made. What
    /// was asked after it is asked anew when its turn comes. Says whether that step can run again now.
    pub fn repeat(&mut self, at: usize) -> bool {
        let is_look = |kind| matches!(kind, StepKind::Fits | StepKind::Safe | StepKind::Test);
        let is_known = self.steps.get(at).is_some_and(|s| is_look(s.kind));
        let last = if self.is_in_merge(at) {
            self.steps.iter().position(|s| s.kind == StepKind::Land)
        } else {
            Some(at)
        };
        // What the branch has already is not looked at again, and neither is what the user did not want.
        let is_landed = |n: usize| n != at && self.steps[n].is_over();
        let Some(last) = last.filter(|n| is_known && !is_landed(*n)) else {
            return false;
        };
        for n in [at, last] {
            let step = &self.steps[n];
            self.steps[n] = WalkStep::new(step.kind, &step.words);
        }
        let later = self.steps[at + 1..].iter_mut();
        for step in later.filter(|s| s.state == StepState::NeedsYou) {
            (step.state, step.note) = (StepState::Waiting, None);
            step.agreed = step.agreed.filter(|is_yes| *is_yes);
        }
        true
    }

    /// Forgets what is known about the merge, because its branch moved.
    pub fn begin_merge_again(&mut self) {
        for at in 0..self.steps.len() {
            if self.is_in_merge(at) {
                let step = &self.steps[at];
                self.steps[at] = WalkStep::new(step.kind, &step.words);
            }
        }
    }

    /// What to make of its merge until now, and why. `None` before something is known.
    pub fn verdict(&self) -> Option<(Verdict, Vec<String>)> {
        self.merge.as_ref().filter(|m| !m.commit.is_empty())?;
        let (mut verdict, mut why) = (Verdict::Ready, Vec::new());
        let mut say = |how: Verdict, words: String| {
            verdict = verdict.max(how);
            why.push(words);
        };
        // A test of a change before or after the merge says nothing about the merge.
        let find = |kind: StepKind| {
            let mut all = self.steps.iter().enumerate();
            all.find(|(at, s)| s.kind == kind && self.is_in_merge(*at))
                .map(|(_, s)| s)
        };
        if let Some(test) = find(StepKind::Test) {
            let failed = test
                .checks
                .iter()
                .filter(|c| c.status == CheckStatus::Failed);
            for check in failed {
                say(Verdict::NotReady, check.detail.clone());
            }
            // Who installs and builds a program did not test it yet.
            let is_tested = |c: &Check| {
                c.kind == CheckKind::Test
                    && matches!(c.status, CheckStatus::Passed | CheckStatus::Failed)
            };
            if test.is_over() && !test.checks.iter().any(is_tested) {
                say(Verdict::Look, not_tested(&test.checks).into());
            }
        }
        if let Some(safety) = find(StepKind::Safe).and_then(|s| s.safety.as_ref()) {
            for risk in &safety.risks {
                let how = match risk.is_serious {
                    true => Verdict::NotReady,
                    false => Verdict::Look,
                };
                say(how, risk.words.clone());
            }
        }
        for (kind, words) in [
            (StepKind::Safe, "Nobody looked for what can go wrong."),
            (
                StepKind::Fits,
                "It was not compared with the linked projects.",
            ),
        ] {
            if find(kind).is_some_and(|s| s.state == StepState::Skipped) {
                say(Verdict::Look, words.into());
            }
        }
        let fits = find(StepKind::Fits).map_or(&[][..], |s| s.fits.as_slice());
        // What is not sure is said too: "ready" would be a promise.
        for fit in fits.iter().filter(|f| f.state != FitState::Has) {
            say(Verdict::Look, fit.words.clone());
        }
        // A project that nobody looked at can lack what the merge needs.
        for kind in [StepKind::Fits, StepKind::Safe] {
            for unread in find(kind).iter().flat_map(|s| &s.unread) {
                say(Verdict::Look, unread.words.clone());
            }
        }
        let files = find(StepKind::Changes).map_or(&[][..], |s| s.files.as_slice());
        let count = files
            .iter()
            .filter(|f| f.sort == FileSort::Migration)
            .count();
        if count > 0 {
            let words = match count {
                1 => "It changes a database: look at the migration.".to_owned(),
                n => format!("It changes a database: look at the {n} migrations."),
            };
            say(Verdict::Look, words);
        }
        Some((verdict, why))
    }
}

string_enum! {
    /// What happened to a file.
    pub enum FileChange {
        /// It was not there before.
        New => "new",
        /// It is different.
        Changed => "changed",
        /// It is gone.
        Deleted => "deleted",
    }
}

string_enum! {
    /// What sort of file it is, by its name.
    pub enum FileSort {
        /// It changes a database.
        Migration => "migration",
        /// It says how the program runs.
        Config => "config",
        /// It names the libraries that are used.
        Dependencies => "dependencies",
        /// It tests something.
        Test => "test",
        /// It is written for people.
        Text => "text",
        /// Everything else.
        Code => "code",
    }
}

/// Files that name libraries, or their exact versions.
const DEPENDENCIES: [&str; 18] = [
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "libs.versions.toml",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "cargo.toml",
    "cargo.lock",
    "go.mod",
    "go.sum",
    "requirements.txt",
    "pyproject.toml",
    "poetry.lock",
    "gemfile",
    "gemfile.lock",
    "composer.json",
];

impl FileSort {
    /// The sort of a path, which has `/` between its folders.
    pub fn of(path: &str) -> Self {
        let path = path.to_lowercase();
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let is_in = |names: &[&str]| folders.split('/').any(|f| names.contains(&f));
        let ends = |ends: &[&str]| ends.iter().any(|e| name.ends_with(e));
        if is_in(&["migration", "migrations", "changelog", "migrate"]) {
            Self::Migration
        } else if DEPENDENCIES.contains(&name) {
            Self::Dependencies
        } else if is_in(&["test", "tests", "__tests__", "spec", "e2e"])
            || name.contains(".test.")
            || name.contains(".spec.")
            || name.contains("_test.")
        {
            Self::Test
        } else if ends(&[".md", ".adoc", ".rst"]) {
            Self::Text
        } else if ends(&[".yml", ".yaml", ".properties", ".toml", ".ini", ".conf"])
            || name.starts_with(".env")
            || name.starts_with("dockerfile")
        {
            Self::Config
        } else {
            Self::Code
        }
    }
}

/// One file that a merge changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BroughtFile {
    /// Its path in the project.
    pub path: String,
    /// What happened to it.
    pub change: FileChange,
    /// What sort of file it is.
    pub sort: FileSort,
    /// Lines that came.
    pub added: u32,
    /// Lines that went.
    pub removed: u32,
}

impl BroughtFile {
    /// A file, sorted by its name.
    pub fn new(path: &str, change: FileChange, added: u32, removed: u32) -> Self {
        Self {
            path: path.to_owned(),
            change,
            sort: FileSort::of(path),
            added,
            removed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::understand::{Asked, AskedPlace, WorkKind};

    fn asked(steps: &[(AskedStep, Option<&str>)], branch: Option<&str>) -> Understood {
        let step = |(step, branch): &(AskedStep, Option<&str>)| Asked {
            step: *step,
            words: step.to_string(),
            quote: "x".into(),
            branch: branch.map(str::to_owned),
        };
        Understood {
            kind: WorkKind::Pull,
            steps: steps.iter().map(step).collect(),
            place: AskedPlace::Current,
            branch: branch.map(str::to_owned),
            gives: "It is merged.".into(),
            question: None,
            projects: Vec::new(),
            uses: Vec::new(),
            document: None,
            brief: Default::default(),
        }
    }

    fn a_walk(steps: Vec<WalkStep>, merge: Option<WalkMerge>) -> Walk {
        Walk {
            id: "w".into(),
            project_id: "p".into(),
            request: "merge staging".into(),
            state: WalkState::Running,
            steps,
            merge,
            way: TaskWay::Normal,
            branch: None,
            talk: Vec::new(),
            linked: Vec::new(),
            waits: false,
            thread: None,
            after: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn a_test(status: CheckStatus) -> Check {
        Check::new(CheckKind::Test, status, "The tests")
    }

    fn kinds(steps: &[WalkStep]) -> Vec<StepKind> {
        steps.iter().map(|s| s.kind).collect()
    }

    #[test]
    fn a_merge_is_looked_at_and_tested_before_its_branch_gets_it() {
        use StepKind::{Answer, Change, Changes, Land, Prepare, Push, Safe, Test};
        let get = (AskedStep::Get, Some("staging"));
        let all = [get, (AskedStep::Answer, None), (AskedStep::Test, None)];
        let (steps, merge) = steps_of(&asked(&all, Some("fix/x")), Some("main")).unwrap();
        assert_eq!(kinds(&steps), [Prepare, Changes, Safe, Test, Land]);
        let merge = merge.unwrap();
        assert_eq!((&*merge.from, &*merge.into), ("staging", "fix/x"));
        // Nobody asked for an opinion, but it is tested all the same.
        let (steps, _) = steps_of(&asked(&[get], None), Some("fix/x")).unwrap();
        assert_eq!(kinds(&steps), [Prepare, Changes, Test, Land]);
        // Tests after a change are about the change.
        let all = [
            get,
            (AskedStep::Change, None),
            (AskedStep::Test, None),
            (AskedStep::Push, None),
        ];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        assert_eq!(
            kinds(&steps),
            [Prepare, Changes, Test, Land, Change, Test, Push]
        );
        // What is asked about the merge stays with it, also when something is written after it.
        let all = [
            get,
            (AskedStep::Answer, None),
            (AskedStep::Test, None),
            (AskedStep::Change, None),
        ];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        assert_eq!(kinds(&steps), [Prepare, Changes, Safe, Test, Land, Change]);
        assert_eq!((&*steps[2].words, &*steps[3].words), ("answer", "test"));
        // An answer that was asked for never takes the look away from the merge, wherever it stands.
        let all = [get, (AskedStep::Change, None), (AskedStep::Answer, None)];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        assert_eq!(
            kinds(&steps),
            [Prepare, Changes, Safe, Test, Land, Change, Answer]
        );
        // Tests between a change and the merge after it are about the change.
        let all = [
            (AskedStep::Change, None),
            (AskedStep::Test, None),
            (AskedStep::Merge, Some("main")),
        ];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        assert_eq!(kinds(&steps), [Change, Test, Prepare, Changes, Test, Land]);
        // The other way round.
        let (_, merge) = steps_of(
            &asked(&[(AskedStep::Merge, Some("main"))], None),
            Some("fix/x"),
        )
        .unwrap();
        assert_eq!(
            merge.map(|m| (m.from, m.into)),
            Some(("fix/x".into(), "main".into()))
        );
        assert!(steps_of(&asked(&[get], None), None).is_err());
        assert!(steps_of(&asked(&[get, get], None), Some("x")).is_err());
    }

    #[test]
    fn a_linked_project_and_a_document_have_their_own_steps() {
        use StepKind::{Changes, Document, Fits, Land, Prepare, Push, Safe, Test};
        let get = (AskedStep::Get, Some("staging"));
        let all = [get, (AskedStep::Answer, None), (AskedStep::Push, None)];
        let mut both = asked(&all, None);
        both.projects = vec![crate::understand::AskedProject {
            name: "billing-config".into(),
            changes: false,
            why: "It has the settings.".into(),
        }];
        both.document = Some(crate::understand::AskedDocument {
            title: "Currency rate".into(),
            quote: "x".into(),
        });
        let (steps, merge) = steps_of(&both, Some("fix/x")).unwrap();
        let order = [Prepare, Changes, Fits, Safe, Test, Land, Document, Push];
        assert_eq!(kinds(&steps), order);
        assert_eq!(steps[6].words, "Currency rate");
        // A document alone is a request too.
        let mut alone = asked(&[], None);
        alone.document = both.document.clone();
        let (steps, _) = steps_of(&alone, Some("fix/x")).unwrap();
        assert_eq!(kinds(&steps), [Document]);
        // A setting that is missing has to be looked at, and one that is there says nothing.
        let (steps, _) = steps_of(&both, Some("fix/x")).unwrap();
        let mut walk = a_walk(steps, merge);
        walk.merge.as_mut().unwrap().commit = "abc".into();
        let fit = |state, words: &str| Fit {
            project_id: "c".into(),
            project: "billing-config".into(),
            name: "RATE_API_URL".into(),
            state,
            place: "application.yml:4".into(),
            there: None,
            words: words.into(),
        };
        let states = [FitState::Missing, FitState::Unclear, FitState::Has];
        walk.steps[2].fits = states.map(|s| fit(s, s.as_str())).to_vec();
        assert_eq!(
            walk.verdict(),
            Some((
                Verdict::Look,
                vec!["missing".to_owned(), "unclear".to_owned()]
            ))
        );
    }

    #[test]
    fn a_linked_project_that_was_not_read_is_a_reason_to_look() {
        let all = [(AskedStep::Get, Some("staging")), (AskedStep::Answer, None)];
        let mut linked = asked(&all, None);
        linked.projects = vec![crate::understand::AskedProject {
            name: "billing-config".into(),
            changes: false,
            why: "It has the settings.".into(),
        }];
        let (steps, merge) = steps_of(&linked, Some("fix/x")).unwrap();
        let mut walk = a_walk(steps, merge);
        walk.merge.as_mut().unwrap().commit = "abc".into();
        walk.steps[4].checks = vec![a_test(CheckStatus::Passed)];
        // What the session itself did not look at is told, and holds nothing back.
        walk.steps[3].safety = Some(SafetyAnswer {
            text: "It adds a rate.".into(),
            risks: Vec::new(),
            not_checked: vec!["The real bank.".into()],
        });
        assert_eq!(walk.verdict(), Some((Verdict::Ready, vec![])));
        for (at, words) in [(2, "It could not be read."), (3, "It is not trusted.")] {
            let mut walk = walk.clone();
            walk.steps[at].unread = vec![Unread {
                project: "billing-config".into(),
                words: words.into(),
            }];
            let expected = Some((Verdict::Look, vec![words.to_owned()]));
            assert_eq!(walk.verdict(), expected);
        }
    }

    #[test]
    fn a_change_after_an_answer_waits_for_a_yes() {
        let words = "The answer is above. Shall this change still be made?";
        let all = [(AskedStep::Answer, None), (AskedStep::Change, None)];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        let mut walk = a_walk(steps, None);
        assert_eq!(walk.asks_first(0), None, "an answer changes nothing");
        walk.steps[0].state = StepState::Done;
        assert_eq!(walk.asks_first(1).as_deref(), Some(words));
        assert!(!walk.agree() && walk.steps[1].agreed.is_none());
        walk.steps[1].agreed = Some(false);
        walk.steps[1].state = StepState::NeedsYou;
        assert_eq!(walk.asks_first(1).as_deref(), Some(words), "no yes yet");
        assert!(!walk.agree(), "it is no yes to a merge");
        assert_eq!(walk.steps[1].agreed, Some(true));
        assert_eq!(walk.asks_first(1), None);
        // One that began before this was asked goes on.
        let mut old = walk.clone();
        (old.steps[1].agreed, old.steps[1].task_id) = (None, Some("t".into()));
        assert_eq!(old.asks_first(1), None);
        // The next change is about the one before it, unless that one was left out.
        walk.steps.push(WalkStep::new(StepKind::Change, ""));
        walk.steps[1].state = StepState::Done;
        assert_eq!(walk.asks_first(2), None);
        walk.steps[1].state = StepState::Skipped;
        assert_eq!(walk.asks_first(2).as_deref(), Some(words));
        // Without an answer nothing is asked.
        walk.steps[0].state = StepState::Skipped;
        assert_eq!(walk.asks_first(2), None);
        let (steps, _) = steps_of(&asked(&all[1..], None), Some("fix/x")).unwrap();
        assert_eq!(a_walk(steps, None).asks_first(0), None);
    }

    #[test]
    fn a_change_after_a_test_begins_only_when_the_test_failed() {
        let all = [(AskedStep::Test, None), (AskedStep::Change, None)];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        let mut walk = a_walk(steps, None);
        let mut asks = |state, checks: &[Check]| {
            (walk.steps[0].state, walk.steps[0].checks) = (state, checks.to_vec());
            walk.asks_first(1)
        };
        let failed = asks(StepState::Failed, &[a_test(CheckStatus::Failed)]);
        assert_eq!(failed, None);
        let built = Check::new(CheckKind::Build, CheckStatus::Passed, "It builds");
        for (checks, begins) in [
            (vec![a_test(CheckStatus::Passed)], "The tests passed."),
            (vec![built], "It was built, but not tested."),
            (vec![], "It was not tested."),
        ] {
            let words = asks(StepState::Done, &checks).expect("it waits");
            assert!(words.starts_with(begins), "{words}");
        }
        // The test of a merge is about the merge.
        let all = [(AskedStep::Get, Some("staging")), all[0], all[1]];
        let (mut steps, merge) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        steps.iter_mut().for_each(|s| s.state = StepState::Done);
        let last = steps.len() - 1;
        assert_eq!(a_walk(steps, merge).asks_first(last), None);
    }

    #[test]
    fn a_change_after_the_answer_about_a_merge_waits_too() {
        let (answer, change) = ((AskedStep::Answer, None), (AskedStep::Change, None));
        let get = (AskedStep::Get, Some("staging"));
        for all in [[get, answer, change], [answer, get, change]] {
            let (mut steps, merge) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
            let last = steps.len() - 1;
            steps[..last]
                .iter_mut()
                .for_each(|s| s.state = StepState::Done);
            let mut walk = a_walk(steps, merge);
            let words = "The answer is above. Shall this change still be made?";
            assert_eq!(walk.asks_first(last).as_deref(), Some(words));
            // Nothing was looked at, so there is no answer.
            walk.steps[2].state = StepState::Skipped;
            assert_eq!(walk.asks_first(last), None);
        }
        // The look that Lodestone added answers no question that stands before the change.
        let all = [change, get, change, answer];
        let (mut steps, merge) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        steps.iter_mut().for_each(|s| s.state = StepState::Done);
        let at = steps.len() - 2;
        assert_eq!(steps[at].kind, StepKind::Change);
        assert_eq!(a_walk(steps, merge).asks_first(at), None);
    }

    #[test]
    fn a_yes_is_for_the_step_where_the_request_stands() {
        let all = [
            (AskedStep::Test, None),
            (AskedStep::Change, None),
            (AskedStep::Get, Some("staging")),
        ];
        let (steps, merge) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        let mut walk = a_walk(steps, merge);
        walk.steps[1].agreed = Some(false);
        assert!(!walk.agree(), "it stands at the test");
        assert_eq!(walk.steps[1].agreed, Some(false));
        let land = walk.steps.len() - 1;
        for step in &mut walk.steps[..land] {
            step.state = StepState::Done;
        }
        assert!(walk.agree(), "it stands at the end of the merge");
    }

    #[test]
    fn a_test_that_runs_again_takes_the_questions_after_it_back() {
        let all = [(AskedStep::Test, None), (AskedStep::Change, None)];
        let (steps, _) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        for (agreed, then) in [(Some(false), None), (Some(true), Some(true))] {
            let mut walk = a_walk(steps.clone(), None);
            walk.steps[0].state = StepState::Done;
            walk.steps[1].state = StepState::NeedsYou;
            walk.steps[1].note = Some("Shall it?".into());
            walk.steps[1].agreed = agreed;
            assert!(walk.repeat(0));
            let mut waits = WalkStep::new(StepKind::Change, &steps[1].words);
            waits.agreed = then;
            assert_eq!(walk.steps[1], waits);
        }
    }

    #[test]
    fn a_step_that_was_kept_before_can_still_be_read() {
        let mut kept = serde_json::to_value(WalkStep::new(StepKind::Change, "x")).unwrap();
        let fields = kept.as_object_mut().unwrap();
        assert!(fields.remove("agreed").is_some() && fields.remove("unread").is_some());
        let step: WalkStep = serde_json::from_value(kept).unwrap();
        assert_eq!(step, WalkStep::new(StepKind::Change, "x"));
    }

    #[test]
    fn a_merge_is_never_called_ready_when_something_was_not_looked_at() {
        let all = [(AskedStep::Get, Some("staging")), (AskedStep::Answer, None)];
        let (steps, merge) = steps_of(&asked(&all, None), Some("fix/x")).unwrap();
        let mut walk = a_walk(steps, merge);
        assert_eq!(walk.verdict(), None);
        walk.merge.as_mut().unwrap().commit = "abc".into();
        walk.steps[3].state = StepState::Done;
        let verdict = |walk: &Walk| walk.verdict().map(|(v, _)| v);
        assert_eq!(verdict(&walk), Some(Verdict::Look), "no command ran");
        let check = |status| Check::new(CheckKind::Test, status, "The tests");
        let built = Check::new(CheckKind::Build, CheckStatus::Passed, "It builds");
        walk.steps[3].checks = vec![built];
        let why = vec!["It was built, but not tested.".to_owned()];
        assert_eq!(walk.verdict(), Some((Verdict::Look, why)));
        walk.steps[3].checks.push(check(CheckStatus::Passed));
        assert_eq!(verdict(&walk), Some(Verdict::Ready));
        walk.steps[1].files = vec![BroughtFile::new(
            "db/migration/V2.sql",
            FileChange::New,
            1,
            0,
        )];
        assert_eq!(verdict(&walk), Some(Verdict::Look));
        walk.steps[3].checks.push(check(CheckStatus::Failed));
        assert_eq!(verdict(&walk), Some(Verdict::NotReady));
        // The tests can run again, and the merge then waits for what they say. After it landed they cannot.
        let mut again = walk.clone();
        for before in &mut again.steps[..3] {
            before.state = StepState::Done;
        }
        assert!(!again.repeat(0), "the merge is not made again this way");
        assert!(again.repeat(3) && again.current() == Some(3));
        assert_eq!(
            verdict(&again),
            Some(Verdict::Look),
            "the migration is still known"
        );
        // Without the tests the merge can go on, but never by itself.
        let mut without = again.clone();
        assert!(without.skip_look() && without.current() == Some(4));
        let (_, why) = without.verdict().expect("the merge is made");
        assert!(why.iter().any(|w| w == "It was not tested."), "{why:?}");
        assert!(!without.skip_look(), "the merge itself is no look");
        again.steps[4].state = StepState::Done;
        assert!(!again.repeat(3));
        again.steps[4].state = StepState::Skipped;
        assert!(!again.repeat(3), "the user said that it is not merged");
        walk.leave_out_merge();
        assert_eq!(walk.current(), None);
        // A test of the work before the merge is not a test of the merge.
        let mut before = WalkStep::new(StepKind::Test, "");
        before.state = StepState::Done;
        before.checks = vec![check(CheckStatus::Passed)];
        walk.steps = vec![before];
        walk.steps.extend(
            [StepKind::Prepare, StepKind::Test, StepKind::Land].map(|k| WalkStep::new(k, "")),
        );
        walk.steps[2].state = StepState::Done;
        assert_eq!(verdict(&walk), Some(Verdict::Look));
    }

    #[test]
    fn a_risk_names_a_file_of_the_change() {
        let files = [BroughtFile::new("a.rs", FileChange::New, 1, 0)];
        let answer = |file: &str| SafetyAnswer {
            text: "It adds a rate.".into(),
            risks: vec![Risk {
                is_serious: false,
                words: "It rounds.".into(),
                file: Some(file.into()),
            }],
            not_checked: Vec::new(),
        };
        assert!(check_safety(&answer("a.rs"), &files).is_empty());
        assert_eq!(check_safety(&answer("b.rs"), &files).len(), 1);
    }

    #[test]
    fn a_file_is_sorted_by_its_name() {
        for (path, sort) in [
            (
                "src/main/resources/db/migration/V7__rates.sql",
                FileSort::Migration,
            ),
            ("pom.xml", FileSort::Dependencies),
            ("app/Cargo.toml", FileSort::Dependencies),
            ("src/test/java/RateTest.java", FileSort::Test),
            ("src/rate.test.ts", FileSort::Test),
            ("src/main/resources/application.yml", FileSort::Config),
            (".env.example", FileSort::Config),
            ("docs/rates.md", FileSort::Text),
            ("src/main/java/Rate.java", FileSort::Code),
        ] {
            assert_eq!(FileSort::of(path), sort, "{path}");
        }
    }
}
