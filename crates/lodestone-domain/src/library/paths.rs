//! Which files a rule is for, as Claude Code decides it: like the lines of a `.gitignore`, and not like the
//! scope of a task (decision D57).

use glob::{MatchOptions, Pattern};

use crate::scope::choices;

/// Whether a rule with these paths comes when the file at `path` is used. A rule without paths is there
/// from the start.
pub fn rule_covers(paths: &[String], path: &str) -> bool {
    let path = path.trim_start_matches("./").trim_start_matches('/');
    paths.is_empty() || paths.iter().any(|glob| covers(glob, path))
}

fn covers(glob: &str, path: &str) -> bool {
    choices(glob.trim()).is_ok_and(|all| all.iter().any(|one| one_covers(one, path)))
}

fn one_covers(glob: &str, path: &str) -> bool {
    // Claude Code takes this end away, so `gen/**` is every folder named `gen`.
    let whole = glob.strip_suffix("/**").unwrap_or(glob);
    let only_folders = whole.ends_with('/');
    let name = whole.trim_end_matches('/');
    // `src/**/` is only the folder at the top.
    let (name, is_at_top) = match name.strip_suffix("/**") {
        Some(folder) => (folder, true),
        None => (name, name.contains('/')),
    };
    if name.is_empty() || name == "**" {
        return true;
    }
    let name = name.trim_start_matches('/');
    let is_like = |text: &str| patterns(name).iter().any(|p| p.matches_with(text, AS_GIT));
    let ends = path.match_indices('/').map(|(at, _)| at);
    let folders = ends.map(|at| &path[..at]);
    let file = (!only_folders).then_some(path);
    folders.chain(file).any(|part| {
        let last = part.rsplit('/').next().unwrap_or(part);
        // A name without a folder can be anywhere.
        is_like(if is_at_top { part } else { last })
    })
}

const AS_GIT: MatchOptions = MatchOptions {
    case_sensitive: false,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

/// The glob as it is meant. A letter behind `\\` stands for itself.
fn patterns(glob: &str) -> Option<Pattern> {
    let mut text = String::new();
    let mut letters = glob.chars();
    while let Some(c) = letters.next() {
        match (c, letters.clone().next()) {
            ('\\', Some(next)) => {
                letters.next();
                text.push_str(&Pattern::escape(&next.to_string()));
            }
            _ => text.push(c),
        }
    }
    Pattern::new(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which rules Claude Code 2.1.356 really read for each file: one session for each file, with a rule for
    /// each glob.
    const MEASURED: &str = include_str!("../../tests/fixtures/rule_paths.json");

    #[test]
    fn paths_mean_what_claude_code_means() {
        let measured: serde_json::Value = serde_json::from_str(MEASURED).unwrap();
        let paths: Vec<&str> = measured["paths"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        for (glob, read) in measured["globs"].as_object().unwrap() {
            let covered: Vec<&str> = paths
                .iter()
                .copied()
                .filter(|p| rule_covers(std::slice::from_ref(glob), p))
                .collect();
            assert_eq!(serde_json::json!(covered), *read, "{glob}");
        }
    }

    #[test]
    fn a_rule_without_paths_is_for_every_file() {
        assert!(rule_covers(&[], "any/file"));
        assert!(rule_covers(&["src/**".into()], "./src/a.rs"));
        assert!(!rule_covers(&["{a".into(), "[".into()], "a"));
    }
}
