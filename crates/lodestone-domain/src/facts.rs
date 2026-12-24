//! How a project works with git: each fact with where it is from. What the user said comes first, then what git and the files
//! say. What nobody knows is not made up.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::branches::Finish;
use crate::git_now::Fact;

/// The names of new branches when nothing says something else.
pub const USUAL_PATTERN: &str = "{type}/{name}";

/// Most rules that are taken from the files of a project.
const MOST_RULES: usize = 10;

/// First parts of names that say what sort of work a branch is.
const TYPES: [&str; 13] = [
    "feat", "feature", "fix", "bugfix", "hotfix", "chore", "docs", "doc", "refactor", "test",
    "perf", "ci", "build",
];

/// How a project works with git.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectFacts {
    /// The main branch. `None` when nobody says which it is.
    pub main: Option<Fact<String>>,
    /// Where work goes when a branch has no target of its own.
    pub target: Option<Fact<String>>,
    /// How it gets there.
    pub finish: Fact<Finish>,
    /// Where new branches start.
    pub base: Option<Fact<String>>,
    /// How they are named.
    pub pattern: Fact<String>,
    /// Branches that a team shares.
    pub shared: Vec<Fact<String>>,
    /// First lines of the last commits, whose style new ones follow.
    pub style: Vec<String>,
    /// The file with the text that pull requests begin with.
    pub template: Option<String>,
    /// Files that can have rules in words.
    pub rule_files: Vec<String>,
    /// Every branch, here and on the remote.
    pub branches: Vec<String>,
}

/// A rule for git, and the line that says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct QuotedRule {
    /// The rule in one short sentence.
    pub rule: String,
    /// The line that says it, copied exactly.
    pub quote: String,
    /// The file with that line, as it was given.
    pub file: String,
}

/// The rules for git that a model found in files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RulesAnswer {
    /// The rules, at most 10.
    pub rules: Vec<QuotedRule>,
}

fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What is wrong with such an answer. A rule counts only when its line is in the file. Empty when it can be used.
pub fn check_rules(answer: &RulesAnswer, files: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.rules.len() > MOST_RULES {
        problems.push(format!("At most {MOST_RULES} rules."));
    }
    for rule in &answer.rules {
        let quote = plain(&rule.quote);
        let file = files.iter().find(|(path, _)| *path == rule.file);
        let is_there = file.is_some_and(|(_, text)| plain(text).contains(&quote));
        if quote.is_empty() || !is_there {
            problems.push(format!(
                "{} does not say \"{}\". Copy a line of the file, or leave the rule out.",
                rule.file, rule.quote
            ));
        }
        if rule.rule.trim().is_empty() {
            problems.push("A rule is empty.".to_owned());
        }
    }
    problems
}

/// How branches are named, by those that are there. `None` when they do not say it.
pub fn usual_pattern(names: &[String]) -> Option<Fact<String>> {
    let mut starts: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut typed, mut all) = (0, 0);
    for name in names {
        all += 1;
        let Some((start, _)) = name.split_once('/') else {
            continue;
        };
        *starts.entry(start).or_default() += 1;
        typed += usize::from(TYPES.contains(&start));
    }
    let found = |pattern: String, count: usize| {
        Fact::new(pattern, format!("{count} of {all} branches are named so"))
    };
    if typed >= 2 && typed * 2 >= all {
        return Some(found(USUAL_PATTERN.to_owned(), typed));
    }
    let (start, count) = starts.into_iter().max_by_key(|(_, count)| *count)?;
    (count >= 2 && count * 2 > all && start != "lodestone")
        .then(|| found(format!("{start}/{{name}}"), count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fact_is_only_what_somebody_said() {
        let names = |all: &[&str]| all.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        let pattern = |all: &[&str]| usual_pattern(&names(all)).map(|f| f.value);
        assert_eq!(
            pattern(&["feat/a", "fix/b", "x"]).as_deref(),
            Some(USUAL_PATTERN)
        );
        assert_eq!(
            pattern(&["team/a", "team/b", "x"]).as_deref(),
            Some("team/{name}")
        );
        assert_eq!(pattern(&["feat/a", "x", "y"]), None);
        // A rule with a line that nobody wrote does not count.
        let files = [(
            "CONTRIBUTING.md".to_owned(),
            "Open a pull request\ninto staging.\n".to_owned(),
        )];
        let rule = |quote: &str| RulesAnswer {
            rules: vec![QuotedRule {
                rule: "Work goes into staging.".into(),
                quote: quote.into(),
                file: "CONTRIBUTING.md".into(),
            }],
        };
        assert!(check_rules(&rule("a pull request into staging."), &files).is_empty());
        assert_eq!(check_rules(&rule("Push to staging."), &files).len(), 1);
    }
}
