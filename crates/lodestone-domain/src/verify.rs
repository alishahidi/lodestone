//! What the verifier found about a task's changes, and the answer of the acceptance review.

use serde::{Deserialize, Serialize};

/// What is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    /// The changed files are inside the task's scope.
    Scope,
    /// The project's dependencies can be installed.
    Install,
    /// The project builds.
    Build,
    /// Its tests pass.
    Test,
    /// Its linter finds nothing.
    Lint,
    /// The acceptance criteria are met.
    Review,
    /// The design of what people see on a screen is good.
    Design,
    /// The projects of a change set fit together.
    Contract,
}

impl CheckKind {
    /// Its name for people.
    pub fn label(self) -> &'static str {
        match self {
            Self::Scope => "Scope check",
            Self::Install => "Install",
            Self::Build => "Build",
            Self::Test => "Tests",
            Self::Lint => "Lint",
            Self::Review => "Acceptance review",
            Self::Design => "Design review",
            Self::Contract => "Contract tests",
        }
    }
}

/// How a check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    /// It is right.
    Passed,
    /// It is wrong, and another attempt may correct it.
    Failed,
    /// It was not looked at, for the reason in the detail.
    Skipped,
    /// It cannot run on this computer. No attempt can change that.
    Unavailable,
}

/// One check and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Check {
    /// What was checked.
    pub kind: CheckKind,
    /// How it ended.
    pub status: CheckStatus,
    /// One line about it, for people.
    pub detail: String,
    /// What says why it failed: the end of a command's output, or one line for each problem.
    pub output: Option<String>,
}

impl Check {
    /// A check without output.
    pub fn new(kind: CheckKind, status: CheckStatus, detail: impl Into<String>) -> Self {
        Self {
            kind,
            status,
            detail: detail.into(),
            output: None,
        }
    }

    /// Adds the output, unless it is empty.
    pub fn with_output(mut self, output: String) -> Self {
        self.output = Some(output).filter(|o| !o.trim().is_empty());
        self
    }
}

/// Every check of one attempt, in the order they ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Report {
    /// The checks.
    pub checks: Vec<Check>,
    /// What the reviewer said about each acceptance criterion. Empty when there was no review.
    #[serde(default)]
    pub criteria: Vec<CriterionReview>,
}

impl Report {
    /// True when nothing failed and somebody looked at the criteria.
    pub fn passed(&self) -> bool {
        let bad = |c: &Check| matches!(c.status, CheckStatus::Failed | CheckStatus::Unavailable);
        let reviewed = |c: &Check| c.kind == CheckKind::Review && c.status == CheckStatus::Passed;
        !self.checks.iter().any(bad) && self.checks.iter().any(reviewed)
    }

    /// True when nothing failed. For work that nobody reviews, because the user wants it so.
    pub fn nothing_failed(&self) -> bool {
        let bad = |c: &Check| matches!(c.status, CheckStatus::Failed | CheckStatus::Unavailable);
        !self.checks.iter().any(bad)
    }

    /// The first check that cannot run on this computer.
    pub fn unavailable(&self) -> Option<&Check> {
        let mut checks = self.checks.iter();
        checks.find(|c| c.status == CheckStatus::Unavailable)
    }

    /// Everything that failed, with its output, for the next attempt.
    pub fn problems(&self) -> String {
        let failed = self.failed().map(|c| {
            let output = c.output.as_deref().unwrap_or_default();
            format!("{}: {}\n{output}", c.kind.label(), c.detail)
                .trim_end()
                .to_owned()
        });
        failed.collect::<Vec<_>>().join("\n\n")
    }

    /// What failed, in one line for people.
    pub fn reason(&self) -> String {
        let failed = self
            .failed()
            .map(|c| format!("{}: {}", c.kind.label(), c.detail));
        failed.collect::<Vec<_>>().join(" ")
    }

    fn failed(&self) -> impl Iterator<Item = &Check> {
        let failed = |c: &&Check| c.status == CheckStatus::Failed;
        self.checks.iter().filter(failed)
    }
}

/// Which acceptance criteria the changes meet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ReviewAnswer {
    /// Exactly one entry for each criterion, in their order.
    pub criteria: Vec<CriterionReview>,
}

/// Whether one criterion is met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CriterionReview {
    /// The criterion's number, from 1.
    pub number: usize,
    /// True only when the changes show that it is met.
    pub met: bool,
    /// One short sentence: where it is met, or what is missing.
    pub reason: String,
}

/// Checks that every one of `count` criteria was judged once, with a reason.
pub fn check_review(answer: &ReviewAnswer, count: usize) -> Vec<String> {
    let mut problems = Vec::new();
    for number in 1..=count {
        let found = answer.criteria.iter().filter(|c| c.number == number);
        match found.count() {
            1 => {}
            0 => problems.push(format!("Criterion {number} was not judged.")),
            _ => problems.push(format!("Criterion {number} was judged more than once.")),
        }
    }
    for c in &answer.criteria {
        if !(1..=count).contains(&c.number) {
            problems.push(format!("There is no criterion {}.", c.number));
        }
        if c.reason.trim().is_empty() {
            problems.push(format!("Criterion {} has no reason.", c.number));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use CheckKind::*;
    use CheckStatus::*;

    fn report(checks: &[(CheckKind, CheckStatus)]) -> Report {
        let checks = checks.iter().map(|(k, s)| Check::new(*k, *s, "Why."));
        Report {
            checks: checks.collect(),
            criteria: vec![],
        }
    }

    #[test]
    fn a_report_passes_only_with_a_review() {
        assert!(report(&[(Scope, Passed), (Test, Skipped), (Review, Passed)]).passed());
        for bad in [
            &[][..],
            &[(Scope, Passed), (Build, Passed)],
            &[(Scope, Passed), (Review, Skipped)],
            &[(Test, Failed), (Review, Passed)],
            &[(Test, Unavailable), (Review, Passed)],
        ] {
            assert!(!report(bad).passed(), "{bad:?}");
        }
    }

    #[test]
    fn the_next_attempt_gets_what_failed_and_nothing_else() {
        let mut report = report(&[(Scope, Passed), (Build, Passed), (Test, Failed)]);
        report.checks[2] = report.checks[2].clone().with_output("1 failed\n".into());
        assert_eq!(report.problems(), "Tests: Why.\n1 failed");
        assert_eq!(report.reason(), "Tests: Why.");
    }

    #[test]
    fn every_criterion_is_judged_once_with_a_reason() {
        let judged = |numbers: &[usize]| ReviewAnswer {
            criteria: numbers
                .iter()
                .map(|n| CriterionReview {
                    number: *n,
                    met: true,
                    reason: "See a.py.".into(),
                })
                .collect(),
        };
        assert!(check_review(&judged(&[2, 1]), 2).is_empty());
        assert_eq!(
            check_review(&judged(&[1, 1, 3]), 2),
            [
                "Criterion 1 was judged more than once.",
                "Criterion 2 was not judged.",
                "There is no criterion 3."
            ]
        );
        let mut silent = judged(&[1]);
        silent.criteria[0].reason = " ".into();
        assert_eq!(check_review(&silent, 1), ["Criterion 1 has no reason."]);
    }
}
