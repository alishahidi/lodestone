//! The design review of a task whose work people see on a screen.

use serde::{Deserialize, Serialize};

use crate::text::one_line;
use crate::verify::{Check, CheckKind, CheckStatus};

/// Most findings of one review. More would not be read, and not be corrected in one attempt.
pub const MAX_FINDINGS: usize = 12;

/// Most characters of each text of a finding.
const MAX_TEXT: usize = 500;

/// What a design review found. Empty when the design is good.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DesignAnswer {
    /// The findings, the worst first, at most 12. Empty when nothing is worth saying.
    pub findings: Vec<DesignFinding>,
}

/// How much a finding weighs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    /// Somebody cannot use the screen, or it breaks a design rule that the project wrote down. The work goes back.
    Must,
    /// It would be better. The user reads it, and the work is accepted.
    Could,
}

/// One thing about the design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DesignFinding {
    /// `must` only when somebody cannot use the screen, or a written rule of the project is broken.
    pub weight: Weight,
    /// The file and the part of the screen, such as `src/Invoices.tsx, the button "Send"`.
    pub place: String,
    /// What is wrong, and for whom, in one or two sentences.
    pub problem: String,
    /// What to do instead, exactly enough to do it.
    pub fix: String,
}

/// Checks that every finding can be used.
pub fn check_design(answer: &DesignAnswer) -> Vec<String> {
    let mut problems = Vec::new();
    let count = answer.findings.len();
    if count > MAX_FINDINGS {
        problems.push(format!(
            "There are {count} findings. Give the {MAX_FINDINGS} that matter most."
        ));
    }
    for (number, finding) in (1..).zip(&answer.findings) {
        for (name, text) in [
            ("place", &finding.place),
            ("problem", &finding.problem),
            ("fix", &finding.fix),
        ] {
            if text.trim().is_empty() {
                problems.push(format!("Finding {number} has no {name}."));
            }
        }
    }
    problems
}

/// The answer as a check of the report. `seen` says what the reviewer looked at, for people.
pub fn judged(answer: &DesignAnswer, seen: &str) -> Check {
    let (must, could): (Vec<_>, Vec<_>) = answer
        .findings
        .iter()
        .partition(|f| f.weight == Weight::Must);
    let line = |(number, f): (usize, &&DesignFinding)| {
        let [place, problem, fix] = [&f.place, &f.problem, &f.fix].map(|t| one_line(t, MAX_TEXT));
        let word = match f.weight {
            Weight::Must => "To correct",
            Weight::Could => "Could be better",
        };
        format!("{number}. {word}: {place}: {problem} Instead: {fix}")
    };
    let lines: Vec<_> = (1..).zip(must.iter().chain(&could)).map(line).collect();
    let status = match must.len() {
        0 => CheckStatus::Passed,
        _ => CheckStatus::Failed,
    };
    let detail = match (must.len(), could.len()) {
        (0, 0) => format!("Nothing to correct. {seen}"),
        (0, n) => format!("Nothing to correct, {n} could be better. {seen}"),
        (n, 0) => format!("{n} to correct. {seen}"),
        (n, m) => format!("{n} to correct, {m} could be better. {seen}"),
    };
    Check::new(CheckKind::Design, status, detail.trim_end()).with_output(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(weight: Weight, place: &str) -> DesignFinding {
        DesignFinding {
            weight,
            place: place.into(),
            problem: "It has\nno name.".into(),
            fix: "Give it one.".into(),
        }
    }

    #[test]
    fn only_what_must_be_corrected_fails_the_work() {
        let of = |findings: &[DesignFinding]| {
            let findings = findings.to_vec();
            judged(&DesignAnswer { findings }, "Seen in the code only.")
        };
        let good = of(&[]);
        assert_eq!(good.status, CheckStatus::Passed);
        assert_eq!(good.output, None);
        let small = of(&[finding(Weight::Could, "a.tsx")]);
        assert_eq!(small.status, CheckStatus::Passed);
        assert!(small.detail.contains("1 could be better"));
        let bad = of(&[
            finding(Weight::Could, "a.tsx"),
            finding(Weight::Must, "b.tsx"),
        ]);
        assert_eq!(bad.status, CheckStatus::Failed);
        assert_eq!(
            bad.output.as_deref(),
            Some(
                "1. To correct: b.tsx: It has no name. Instead: Give it one.\n\
                 2. Could be better: a.tsx: It has no name. Instead: Give it one."
            )
        );
    }

    #[test]
    fn a_finding_says_where_what_and_how() {
        let mut empty = finding(Weight::Must, " ");
        empty.fix.clear();
        let findings = vec![empty];
        let problems = check_design(&DesignAnswer { findings });
        assert_eq!(
            problems,
            ["Finding 1 has no place.", "Finding 1 has no fix."]
        );
        let findings = vec![finding(Weight::Could, "a"); MAX_FINDINGS + 1];
        assert_eq!(check_design(&DesignAnswer { findings }).len(), 1);
    }
}
