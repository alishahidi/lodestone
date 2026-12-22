//! The repo map: which files a task should know, and what is in them, up to a size.

use std::collections::BTreeSet;

use lodestone_domain::scope::{is_reserved, Scope};
use lodestone_domain::tokens::estimate_tokens;

use crate::outline::Declaration;
use crate::secrets::is_secret;

/// How close a file is to a task, the closest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Closeness {
    /// The plan names it as one to read first.
    Named,
    /// The task may change it.
    InScope,
    /// It is in a folder with one of those.
    Near,
    /// Any other file of the project.
    Other,
}

/// A file of the project, and how close it is to the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    /// Its path in the project, with `/`.
    pub path: String,
    /// How close it is.
    pub closeness: Closeness,
}

/// Files that programs write. They are long and say nothing.
const WRITTEN: [&str; 12] = [
    "cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "poetry.lock",
    "uv.lock",
    "pipfile.lock",
    "go.sum",
    "gradlew",
    "gradlew.bat",
];

/// Puts the project's files in the order in which a task should know them, the closest first.
/// Files that may hold secrets, and those that programs write, are left out, also when the task
/// names them.
pub fn rank(files: &[String], named: &[String], scope: &Scope) -> Vec<Ranked> {
    let named: Vec<&str> = named.iter().map(|p| p.trim_start_matches("./")).collect();
    let useful = files.iter().filter(|path| is_useful(path));
    let mut ranked: Vec<Ranked> = useful
        .map(|path| Ranked {
            closeness: if named.contains(&path.as_str()) {
                Closeness::Named
            } else if scope.allows(path) {
                Closeness::InScope
            } else {
                Closeness::Other
            },
            path: path.clone(),
        })
        .collect();
    let close = ranked.iter().filter(|f| f.closeness < Closeness::Other);
    let folders: BTreeSet<String> = close.map(|f| folder(&f.path).to_owned()).collect();
    for file in &mut ranked {
        if file.closeness == Closeness::Other && folders.contains(folder(&file.path)) {
            file.closeness = Closeness::Near;
        }
    }
    // The order of the plan for those it names, and of the paths for the rest.
    let place = |path: &str| named.iter().position(|n| *n == path);
    ranked.sort_by(|a, b| {
        let key = |f: &Ranked| (f.closeness, place(&f.path));
        key(a).cmp(&key(b)).then_with(|| a.path.cmp(&b.path))
    });
    ranked
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn is_useful(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let written = WRITTEN.contains(&name.as_str()) || name.contains(".min.");
    // A line break in a name could look like a part of the prompt.
    let strange = path.contains(char::is_control);
    !(written || strange || is_reserved(path) || is_secret(path))
}

/// What the map says about one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The file.
    pub file: Ranked,
    /// What it is for, in one line, when that is known.
    pub purpose: Option<String>,
    /// What it declares.
    pub declarations: Vec<Declaration>,
}

impl Entry {
    fn line(&self) -> String {
        match &self.purpose {
            Some(purpose) => format!("- {}: {purpose}\n", self.file.path),
            None => format!("- {}\n", self.file.path),
        }
    }

    fn whole(&self) -> String {
        let mut text = self.line();
        for d in &self.declarations {
            let indent = "  ".repeat(d.depth + 2);
            text.push_str(&format!("{indent}{}\n", d.signature));
        }
        text
    }
}

/// The map as text for a prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Map {
    /// One line for each file, and one for each thing it declares.
    pub text: String,
    /// How many files are on it.
    pub files: usize,
}

/// Writes the map of a project with `all` files, in at most about `limit` tokens. `entries` come in
/// the order of [`rank`]. What a file declares is left out first, then the files at the end.
pub fn draw(entries: &[Entry], all: usize, limit: usize) -> Map {
    let mut map = Map::default();
    // What the last line needs.
    let mut left = limit.saturating_sub(20);
    for entry in entries {
        let whole = entry.whole();
        let detailed = entry.file.closeness < Closeness::Other;
        let choices = [detailed.then_some(whole), Some(entry.line())];
        let fits = |text: &String| estimate_tokens(text) <= left;
        let Some(text) = choices.into_iter().flatten().find(fits) else {
            break;
        };
        left -= estimate_tokens(&text);
        map.text.push_str(&text);
        map.files += 1;
    }
    let more = all.saturating_sub(map.files);
    if map.files > 0 && more > 0 {
        let files = if more == 1 { "file is" } else { "files are" };
        map.text
            .push_str(&format!("{more} more {files} not listed.\n"));
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_closest_files_come_first_and_secrets_never() {
        let files = strings(&[
            "Cargo.lock",
            "README.md",
            ".env",
            ".lodestone/docs/RULES.md",
            "src/billing/rate.rs",
            "src/billing/total.rs",
            "src/billing/server.key",
            "src/main.rs",
            "src/money/round.rs",
            "src/money/two\nlines.rs",
            "web/app.min.js",
        ]);
        let scope = Scope::new(&strings(&["src/billing/total.rs", ".env"])).unwrap();
        let named = strings(&["./src/money/round.rs", "README.md", ".env", "gone.rs"]);
        let ranked = rank(&files, &named, &scope);
        let got: Vec<_> = ranked
            .iter()
            .map(|f| (f.path.as_str(), f.closeness))
            .collect();
        assert_eq!(
            got,
            [
                ("src/money/round.rs", Closeness::Named),
                ("README.md", Closeness::Named),
                ("src/billing/total.rs", Closeness::InScope),
                ("src/billing/rate.rs", Closeness::Near),
                ("src/main.rs", Closeness::Other),
            ]
        );
    }

    fn entry(path: &str, closeness: Closeness, declarations: usize) -> Entry {
        let one = |n| Declaration {
            depth: n % 2,
            signature: format!("fn number_{n}()"),
        };
        Entry {
            file: Ranked {
                path: path.into(),
                closeness,
            },
            purpose: (declarations > 0).then(|| "Counts.".into()),
            declarations: (0..declarations).map(one).collect(),
        }
    }

    #[test]
    fn a_map_says_what_is_in_the_close_files() {
        let entries = [
            entry("src/a.rs", Closeness::InScope, 2),
            entry("notes.txt", Closeness::Near, 0),
            entry("src/far.rs", Closeness::Other, 2),
        ];
        let map = draw(&entries, 5, 1_000);
        assert_eq!(
            map.text,
            "- src/a.rs: Counts.\n    fn number_0()\n      fn number_1()\n- notes.txt\n- \
             src/far.rs: Counts.\n2 more files are not listed.\n"
        );
        assert_eq!(map.files, 3);
        assert_eq!(draw(&[], 0, 1_000), Map::default());
    }

    #[test]
    fn a_map_never_gets_longer_than_its_limit() {
        let entries: Vec<_> = (0..50)
            .map(|n| entry(&format!("src/file_{n}.rs"), Closeness::InScope, 30))
            .collect();
        for limit in [0, 10, 25, 60, 300, 2_000] {
            let map = draw(&entries, 50, limit);
            assert!(estimate_tokens(&map.text) <= limit, "{limit}: {}", map.text);
        }
        // What the files declare goes first, so that more files fit.
        let small = draw(&entries, 50, 60);
        assert!(small.files > 1 && !small.text.contains("number_0"));
    }
}
