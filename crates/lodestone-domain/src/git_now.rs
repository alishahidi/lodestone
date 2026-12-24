//! How the user's own folder stands in git, and what fits next. Facts say where they come from: nothing is made up.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::branches::{is_shared, Finish, PullState};
use crate::enums::ParseEnumError;

string_enum! {
    /// What fits next in git. Nothing of it happens without a click.
    pub enum NextStep {
        /// Git is in the middle of something that the user began.
        EndIt => "end_it",
        /// There are changes to look at, and to commit.
        Look => "look",
        /// The branch is pushed.
        Push => "push",
        /// Others are asked to take it in.
        PullRequest => "pull_request",
        /// It is merged into its target.
        Merge => "merge",
        /// The target has the work, and is pushed.
        PushTarget => "push_target",
        /// Nobody knows where the work goes.
        ChooseTarget => "choose_target",
        /// There is nothing to do.
        Nothing => "nothing",
    }
}

/// Something about a project, and how Lodestone knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Fact<T> {
    /// What is so.
    pub value: T,
    /// Where that is from, in a few words.
    pub why: String,
}

impl<T> Fact<T> {
    /// A fact with its source.
    pub fn new(value: T, why: impl Into<String>) -> Self {
        let why = why.into();
        Self { value, why }
    }
}

/// How the user's folder stands in git.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GitNow {
    /// The branch that is checked out. `None` when it is a commit without a branch.
    pub branch: Option<String>,
    /// The team shares it, so work usually does not go right onto it.
    pub is_shared: bool,
    /// Where its work goes. `None` for a shared branch, and when nobody knows.
    pub target: Option<Fact<String>>,
    /// Every branch that can be the target.
    pub targets: Vec<String>,
    /// How work gets there.
    pub finish: Fact<Finish>,
    /// Files that are not committed.
    pub changed: u32,
    /// The remote. `None` when there is none, or no telling which.
    pub remote: Option<String>,
    /// Commits that the remote does not have.
    pub unpushed: u32,
    /// Commits on the same branch of the remote that are not here.
    pub incoming: u32,
    /// Commits that the target does not have. `None` without a target.
    pub ahead: Option<u32>,
    /// Commits of the target that are not here.
    pub behind: Option<u32>,
    /// Commits of the target on this computer that the remote does not have.
    pub target_unpushed: u32,
    /// What git is in the middle of, such as "a merge".
    pub middle: Option<String>,
    /// The address of the branch's pull request.
    pub pr_url: Option<String>,
    /// How that was when Lodestone looked last.
    pub pr_state: Option<PullState>,
    /// The last commit, when it can be taken back.
    pub undoable: Option<String>,
    /// The last commit, when it is a merge that Lodestone made and that can be taken back.
    pub undoable_merge: Option<String>,
    /// What fits next.
    pub next: NextStep,
    /// What fits for the commits that are there, when the changes stay as they are: some files are never committed.
    pub beside: NextStep,
}

impl GitNow {
    /// What fits next, by everything else that is known.
    pub fn next_step(&self) -> NextStep {
        if self.middle.is_some() {
            return NextStep::EndIt;
        }
        match self.changed > 0 {
            true => NextStep::Look,
            false => self.step_of_commits(),
        }
    }

    /// What fits for the commits, whatever else is in the folder.
    pub fn step_of_commits(&self) -> NextStep {
        let can_push = self.remote.is_some() && self.unpushed > 0;
        let push_or_nothing = match can_push {
            true => NextStep::Push,
            false => NextStep::Nothing,
        };
        if self.branch.is_none() {
            return NextStep::Nothing;
        }
        if self.is_shared {
            return push_or_nothing;
        }
        if self.target.is_none() {
            return match can_push {
                true => NextStep::Push,
                false => NextStep::ChooseTarget,
            };
        }
        let has_work = self.ahead.is_some_and(|n| n > 0);
        match self.finish.value {
            Finish::Merge if has_work => NextStep::Merge,
            Finish::Merge if self.remote.is_some() && self.target_unpushed > 0 => {
                NextStep::PushTarget
            }
            Finish::Merge => NextStep::Nothing,
            Finish::Keep => push_or_nothing,
            Finish::PullRequest if can_push => NextStep::Push,
            Finish::PullRequest if has_work && self.remote.is_some() && self.pr_state.is_none() => {
                NextStep::PullRequest
            }
            Finish::PullRequest => NextStep::Nothing,
        }
    }
}

/// Where earlier work of a project went, by the messages of its merges: the branch that took in the most others. A merge of
/// a shared branch only brings a branch up to date, and one merge is no habit.
pub fn usual_target(merges: &[String], main: Option<&str>) -> Option<Fact<String>> {
    let mut into: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for message in merges {
        let Some((from, to)) = message.lines().next().and_then(read_merge) else {
            continue;
        };
        if !is_shared(from) && Some(from) != main {
            into.entry(to).or_default().insert(from);
        }
    }
    let mut counted: Vec<_> = into.iter().map(|(to, from)| (from.len(), *to)).collect();
    counted.sort_unstable_by(|a, b| b.cmp(a));
    let (count, to) = *counted.first()?;
    // Two that took in as many are no answer.
    let is_clear = counted.get(1).is_none_or(|(other, _)| *other < count);
    (count >= 2 && is_clear).then(|| {
        Fact::new(
            to.to_owned(),
            format!("{count} earlier branches went into it"),
        )
    })
}

/// Reads "Merge branch 'a' into b", as git and GitLab write it.
fn read_merge(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("Merge branch '")?;
    let (from, to) = rest.split_once("' into ")?;
    Some((from, to.trim().trim_matches('\'')))
}

/// Whether work comes in by pull requests, by the last messages on the target. `None` when they do not say.
pub fn usual_finish(messages: &[String]) -> Option<Fact<Finish>> {
    let by_request = |m: &&String| {
        let first = m.lines().next().unwrap_or_default();
        let squashed = first
            .rsplit_once(" (#")
            .and_then(|(_, end)| end.strip_suffix(')'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        squashed || first.starts_with("Merge pull request #") || m.contains("See merge request ")
    };
    let requests = messages.iter().filter(by_request).count();
    let plain = messages.iter().filter(|m| !by_request(m));
    let plain = plain.filter(|m| m.starts_with("Merge branch '")).count();
    match (requests, plain) {
        (0, 0) => None,
        (requests, plain) if requests >= plain => Some(Fact::new(
            Finish::PullRequest,
            format!("{requests} of its last changes came by pull request"),
        )),
        (_, plain) => Some(Fact::new(
            Finish::Merge,
            format!("{plain} of its last merges had no pull request"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> GitNow {
        GitNow {
            branch: Some("feat/user-change-name".into()),
            is_shared: false,
            target: Some(Fact::new("staging".into(), "you chose it")),
            targets: vec!["staging".into()],
            finish: Fact::new(Finish::PullRequest, "a test"),
            changed: 0,
            remote: Some("origin".into()),
            unpushed: 0,
            incoming: 0,
            ahead: Some(0),
            behind: Some(0),
            target_unpushed: 0,
            middle: None,
            pr_url: None,
            pr_state: None,
            undoable: None,
            undoable_merge: None,
            next: NextStep::Nothing,
            beside: NextStep::Nothing,
        }
    }

    #[test]
    fn there_is_one_next_step_from_the_change_to_the_pull_request() {
        let mut g = now();
        assert_eq!(g.next_step(), NextStep::Nothing);
        (g.changed, g.unpushed, g.ahead) = (3, 1, Some(1));
        assert_eq!(g.next_step(), NextStep::Look);
        g.changed = 0;
        assert_eq!(g.next_step(), NextStep::Push);
        g.unpushed = 0;
        assert_eq!(g.next_step(), NextStep::PullRequest);
        g.pr_state = Some(PullState::Open);
        assert_eq!(g.next_step(), NextStep::Nothing);
        g.middle = Some("a merge".into());
        assert_eq!(g.next_step(), NextStep::EndIt);
    }

    #[test]
    fn a_project_without_pull_requests_merges_and_then_pushes_the_target() {
        let mut g = now();
        g.finish.value = Finish::Merge;
        (g.unpushed, g.ahead) = (1, Some(1));
        assert_eq!(g.next_step(), NextStep::Merge);
        (g.ahead, g.target_unpushed) = (Some(0), 1);
        assert_eq!(g.next_step(), NextStep::PushTarget);
        g.remote = None;
        assert_eq!(g.next_step(), NextStep::Nothing);
    }

    #[test]
    fn a_target_that_nobody_knows_is_asked_for() {
        let mut g = now();
        (g.target, g.ahead) = (None, None);
        assert_eq!(g.next_step(), NextStep::ChooseTarget);
        g.is_shared = true;
        assert_eq!(g.next_step(), NextStep::Nothing);
    }

    fn all(messages: &[&str]) -> Vec<String> {
        messages.iter().map(|m| (*m).to_owned()).collect()
    }

    #[test]
    fn the_target_is_where_earlier_work_went() {
        let merges = all(&[
            "Merge branch 'feat/a' into staging",
            "Merge branch 'fix/b' into 'staging'\n\nSee merge request acme/x!4",
            // These only bring a branch up to date.
            "Merge branch 'main' into feat/c",
            "Merge branch 'develop' into feat/c",
            "Merge branch 'feat/d' into feat/c",
        ]);
        assert_eq!(
            usual_target(&merges, Some("main")).unwrap().value,
            "staging"
        );
        assert_eq!(usual_target(&merges[2..], Some("main")), None);
    }

    #[test]
    fn pull_requests_are_seen_in_the_messages() {
        let value = |m: &[&str]| usual_finish(&all(m)).map(|f| f.value);
        assert_eq!(
            value(&["Add rates (#12)", "Fix"]),
            Some(Finish::PullRequest)
        );
        assert_eq!(
            value(&["Merge pull request #3 from acme/a"]),
            Some(Finish::PullRequest)
        );
        assert_eq!(
            value(&["Merge branch 'a'", "Merge branch 'b'", "x (#1)"]),
            Some(Finish::Merge)
        );
        assert_eq!(value(&["Fix (#total)", "Fix"]), None);
    }
}
