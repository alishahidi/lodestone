//! What came of checking the projects of a change set together, side by side.

use serde::{Deserialize, Serialize};

use crate::entities::{Id, Timestamp};
use crate::verify::{Check, CheckKind, CheckStatus};

/// Which change of each project counts: the commit of its task, or `None` for a project that stays as it was.
pub type Commits = Vec<(Id, Option<String>)>;

/// One check of all projects of a change set together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Together {
    /// One for each project, in the order of the change set.
    pub parts: Vec<TogetherPart>,
    /// Why it could not be made, or not to its end.
    pub problem: Option<String>,
    /// When it ended.
    pub checked_at: Timestamp,
}

/// One project in a check of all together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TogetherPart {
    /// The project.
    pub project_id: Id,
    /// The commit of its task. `None` when the project was there without a change.
    pub commit: Option<String>,
    /// Without a change: the commit that the user had there, which was checked instead.
    #[serde(default)]
    pub own_commit: Option<String>,
    /// What was run in it.
    pub checks: Vec<Check>,
}

/// How such a check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TogetherOutcome {
    /// The contract tests passed.
    Passed,
    /// Something is wrong when the projects are together.
    Failed,
    /// No project has contract tests, so nobody knows whether the projects fit together.
    NoTests,
    /// It could not be found out on this computer.
    Unknown,
}

impl Together {
    /// How it ended. It passes only when contract tests ran and passed.
    pub fn outcome(&self) -> TogetherOutcome {
        let checks = || self.parts.iter().flat_map(|p| &p.checks);
        let any = |status| checks().any(|c| c.status == status);
        if any(CheckStatus::Failed) {
            TogetherOutcome::Failed
        } else if self.problem.is_some() || any(CheckStatus::Unavailable) {
            TogetherOutcome::Unknown
        } else if checks().any(|c| c.kind == CheckKind::Contract) {
            TogetherOutcome::Passed
        } else {
            TogetherOutcome::NoTests
        }
    }

    /// Whether it was made for these commits. Otherwise it says nothing about the projects as they are now. What the
    /// user has in a project without a change is not compared here: see [`TogetherPart::own_commit`].
    pub fn is_for(&self, commits: &Commits) -> bool {
        let own = self.parts.iter().map(|p| (&p.project_id, &p.commit));
        own.eq(commits.iter().map(|(id, commit)| (id, commit)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CheckKind::*;
    use CheckStatus::*;

    fn report(checks: &[(CheckKind, CheckStatus)], problem: Option<&str>) -> Together {
        let checks = checks.iter().map(|(k, s)| Check::new(*k, *s, ""));
        Together {
            parts: vec![TogetherPart {
                project_id: "lib".into(),
                commit: Some("a1".into()),
                own_commit: None,
                checks: checks.collect(),
            }],
            problem: problem.map(Into::into),
            checked_at: 0,
        }
    }

    #[test]
    fn it_passes_only_when_contract_tests_ran() {
        let outcome = |checks: &[_], problem| report(checks, problem).outcome();
        let passed = [(Build, Passed), (Contract, Passed)];
        assert_eq!(outcome(&passed, None), TogetherOutcome::Passed);
        assert_eq!(outcome(&passed, Some("Stopped")), TogetherOutcome::Unknown);
        assert_eq!(outcome(&[(Build, Passed)], None), TogetherOutcome::NoTests);
        assert_eq!(outcome(&[], None), TogetherOutcome::NoTests);
        let failed = [(Build, Failed), (Contract, Skipped)];
        assert_eq!(outcome(&failed, None), TogetherOutcome::Failed);
        let missing = [(Contract, Unavailable)];
        assert_eq!(outcome(&missing, None), TogetherOutcome::Unknown);
    }

    #[test]
    fn it_counts_only_for_its_own_commits() {
        let made = report(&[], None);
        let commits = |commit: Option<&str>| vec![("lib".to_owned(), commit.map(Into::into))];
        assert!(made.is_for(&commits(Some("a1"))));
        assert!(!made.is_for(&commits(Some("b2"))));
        assert!(!made.is_for(&commits(None)));
        assert!(!made.is_for(&vec![]));
    }
}
