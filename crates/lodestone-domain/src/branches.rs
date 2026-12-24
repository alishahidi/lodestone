//! How a project works with branches: their names, where they start, and what happens when their work is over.

use serde::{Deserialize, Serialize};

use crate::enums::ParseEnumError;

/// Longest pattern and longest name of a branch, in characters.
pub const MAX_NAME: usize = 100;

/// Longest text with the user's own rules for git.
pub const MAX_RULES: usize = 2_000;

/// Longest part of a name that comes from the request.
const MAX_WORDS: usize = 40;

/// Branches that a team shares. Lodestone never lets a session's work go right onto them.
const SHARED: [&str; 5] = ["main", "master", "develop", "development", "trunk"];

string_enum! {
    /// What the user wants when the work on a branch is over. Nothing of it happens without a click.
    pub enum Finish {
        /// It is merged into the branch it started from.
        Merge => "merge",
        /// It is pushed, and a pull request asks others to look at it.
        PullRequest => "pull_request",
        /// It stays as it is.
        Keep => "keep",
    }
}

/// What the user said about how a project works with git. What is `None` is found out: see [`crate::facts`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct BranchSettings {
    /// The pattern of a name, with `{type}`, `{name}` and `{key}`.
    pub pattern: Option<String>,
    /// The main branch.
    pub main: Option<String>,
    /// The branch that new ones start from.
    pub base: Option<String>,
    /// Where work goes when a branch has no target of its own.
    pub target: Option<String>,
    /// What happens when the work is over.
    pub finish: Option<Finish>,
    /// More branches that a team shares.
    pub protected: Vec<String>,
    /// The user's own rules for names, commit messages and pull requests. Claude Code follows them.
    pub rules: String,
}

impl BranchSettings {
    /// Checks what the user typed. Gives a readable reason when it is wrong.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(pattern) = &self.pattern {
            if !pattern.contains("{name}") && !pattern.contains("{key}") {
                return Err(
                    "The pattern of a branch needs {name} or {key}, so that each has its own name."
                        .into(),
                );
            }
            let example = name_from(pattern, "Say hello", "BIL-1");
            name_problem(&example).map_or(Ok(()), Err)?;
        }
        let named = [&self.main, &self.base, &self.target];
        for name in named.into_iter().flatten().chain(&self.protected) {
            name_problem(name).map_or(Ok(()), Err)?;
        }
        if self.rules.chars().count() > MAX_RULES {
            return Err(format!(
                "The rules for git have at most {MAX_RULES} characters."
            ));
        }
        Ok(())
    }
}

/// The branch that the user chose for a piece of work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BranchChoice {
    /// Its name.
    pub name: String,
    /// The branch that it starts from, and that it is merged into.
    pub base: String,
    /// What happens when the work is over.
    pub finish: Finish,
    /// It does not exist yet.
    pub is_new: bool,
}

/// What Lodestone knows about a branch of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProjectBranch {
    /// Its name.
    pub name: String,
    /// The branch that it started from.
    pub base: String,
    /// What the user wants when the work is over.
    pub finish: Finish,
    /// The user made it, so Lodestone does not delete it.
    pub is_users: bool,
    /// The address of its pull request.
    pub pr_url: Option<String>,
    /// How that is, as it was seen last.
    pub pr_state: Option<PullState>,
}

string_enum! {
    /// How a pull request is.
    pub enum PullState {
        /// It waits.
        Open => "open",
        /// It was merged.
        Merged => "merged",
        /// It was closed without that.
        Closed => "closed",
    }
}

/// Words for git that follow the rules of the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GitWords {
    /// The name of a branch, or the title of a pull request.
    pub title: String,
    /// The text of a pull request.
    pub text: String,
}

/// Whether a team shares this branch by its name.
pub fn is_shared(name: &str) -> bool {
    SHARED.contains(&name)
}

/// What is wrong with the name of a branch, if something is. Stricter than git, so that it can stand in any command.
pub fn name_problem(name: &str) -> Option<String> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.');
    let is_bad = |part: &str| {
        part.is_empty()
            || part.starts_with(['.', '-'])
            || part.ends_with('.')
            || part.ends_with(".lock")
    };
    let wrong = name.len() > MAX_NAME
        || !name.chars().all(is_plain)
        || name.contains("..")
        || name == "HEAD"
        || name.split('/').any(is_bad);
    wrong.then(|| {
        format!("\"{name}\" cannot be the name of a branch. Use letters, digits, - and /, such as feat/count-words.")
    })
}

/// Small words that say nothing in a name.
const SMALL: [&str; 22] = [
    "a",
    "an",
    "the",
    "to",
    "of",
    "that",
    "which",
    "and",
    "in",
    "on",
    "for",
    "with",
    "is",
    "it",
    "its",
    "please",
    "add",
    "create",
    "make",
    "implement",
    "fix",
    "returns",
];

/// What sort of work a request is, by its words: the first part of many names, such as `feat`.
pub fn type_of(request: &str) -> &'static str {
    let text = request.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |some: &[&str]| words.iter().take(12).any(|w| some.contains(w));
    if has(&[
        "fix", "bug", "broken", "crash", "crashes", "wrong", "error", "fails", "repair", "درست",
        "باگ", "خطا",
    ]) {
        "fix"
    } else if has(&["refactor", "rename", "simplify", "restructure", "cleanup"]) {
        "refactor"
    } else if has(&["readme", "docs", "documentation", "document", "describe"]) {
        "docs"
    } else if has(&["test", "tests"]) {
        "test"
    } else if has(&["upgrade", "bump", "dependency", "dependencies", "ci"]) {
        "chore"
    } else {
        "feat"
    }
}

/// The name of a new branch: the pattern filled in from the request and the key of its task.
pub fn name_from(pattern: &str, request: &str, key: &str) -> String {
    let words = request
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty());
    let words: Vec<String> = words.map(str::to_ascii_lowercase).collect();
    let telling: Vec<&String> = words
        .iter()
        .filter(|w| !SMALL.contains(&w.as_str()))
        .collect();
    let used = if telling.is_empty() {
        words.iter().collect()
    } else {
        telling
    };
    let mut name = String::new();
    for word in used {
        if name.len() + word.len() > MAX_WORDS {
            break;
        }
        if !name.is_empty() {
            name.push('-');
        }
        name.push_str(word);
    }
    if name.is_empty() {
        name.push_str("work");
    }
    pattern
        .trim()
        .replace("{type}", type_of(request))
        .replace("{key}", key)
        .replace("{name}", &name)
}

/// The same name with a number behind it, when it is taken.
pub fn free_name(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    if !is_taken(name) {
        return name.to_owned();
    }
    let more = (2u32..).map(|n| format!("{name}-{n}"));
    more.into_iter().find(|n| !is_taken(n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_follows_the_pattern_of_the_project() {
        let request =
            "Add a function count_words(text) to notes.py that returns the number of words.";
        assert_eq!(
            name_from("{type}/{name}", request, "NOT-3"),
            "feat/function-count-words-text-notes-py-number"
        );
        assert_eq!(
            name_from("fix/{key}-{name}", "Fix the wrong total", "BIL-3"),
            "fix/BIL-3-wrong-total"
        );
        assert_eq!(
            name_from("{type}/{name}", "Fix the wrong total", ""),
            "fix/wrong-total"
        );
        // Without a Latin letter there are no words to use.
        assert_eq!(name_from("{type}/{name}", "یک تست بنویس", ""), "feat/work");
        assert_eq!(
            free_name("fix/a", |n| n == "fix/a" || n == "fix/a-2"),
            "fix/a-3"
        );
    }

    #[test]
    fn a_name_can_stand_in_any_command() {
        for good in [
            "main",
            "feat/count-words",
            "fix/BIL-3_x.1",
            "lodestone/tasks",
        ] {
            assert_eq!(name_problem(good), None, "{good}");
        }
        for bad in [
            "", "-x", "a b", "a..b", "/a", "a/", "a//b", "a/.b", "a.lock", "a;b", "$x", "HEAD",
            "a~1", "a@{1}", "a/-b",
        ] {
            assert!(name_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn a_pattern_gives_each_branch_its_own_name() {
        let with = |pattern: &str| BranchSettings {
            pattern: Some(pattern.into()),
            ..Default::default()
        };
        assert!(BranchSettings::default().validate().is_ok());
        assert!(with("team/{key}").validate().is_ok());
        assert!(with("feature").validate().is_err());
        assert!(with("a b/{name}").validate().is_err());
        assert!(with("{who}/{name}").validate().is_err());
    }
}
