//! Which files a task may change.

use glob::{MatchOptions, Pattern};

/// Most globs one glob with groups may stand for.
const MAX_CHOICES: usize = 256;

/// Folders no task may touch, whatever its scope says.
const RESERVED: [&str; 2] = [".git", ".lodestone"];

/// Files that a package manager writes when a file of the other name changes.
const LOCK_FILES: [(&str, &str); 7] = [
    ("Cargo.lock", "Cargo.toml"),
    ("package-lock.json", "package.json"),
    ("pnpm-lock.yaml", "package.json"),
    ("yarn.lock", "package.json"),
    ("go.sum", "go.mod"),
    ("poetry.lock", "pyproject.toml"),
    ("uv.lock", "pyproject.toml"),
];

/// A glob that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("\"{glob}\" is not a valid glob: {reason}.")]
pub struct GlobError {
    /// The glob as it is written.
    pub glob: String,
    /// What is wrong with it.
    pub reason: String,
}

/// The files a task may change, from its globs. A folder stands for everything in it.
#[derive(Debug, Clone)]
pub struct Scope {
    patterns: Vec<Pattern>,
    /// The same as parts between `/`, one list for each choice of a group, in small letters.
    paths: Vec<Vec<String>>,
}

impl Scope {
    /// Reads the globs. Paths are relative to the project and use `/`.
    pub fn new(globs: &[String]) -> Result<Self, GlobError> {
        let mut patterns = Vec::new();
        let mut paths = Vec::new();
        for glob in globs {
            let broken = |reason: String| GlobError {
                glob: glob.clone(),
                reason,
            };
            let path = glob.trim_start_matches("./").trim_end_matches('/');
            for choice in choices(path).map_err(broken)? {
                // Some frameworks have folders that are really named `[id]`.
                let literal = choice.replace('[', "[[]");
                for text in [&choice, &literal] {
                    for text in [text.clone(), format!("{text}/**")] {
                        let pattern = Pattern::new(&text);
                        patterns.push(pattern.map_err(|e| broken(e.msg.to_owned()))?);
                    }
                }
                let choice = choice.to_lowercase();
                let below = (!is_file(&choice)).then_some(ANY_DEPTH);
                let parts = choice.split('/').chain(below);
                paths.push(parts.map(str::to_owned).collect());
            }
        }
        Ok(Self { patterns, paths })
    }

    /// Whether one file could be in both scopes. In doubt it says yes: two tasks that wait for each
    /// other lose time, two that change one file lose work.
    pub fn overlaps(&self, other: &Self) -> bool {
        let mut paths = self.paths.iter();
        paths.any(|one| other.paths.iter().any(|other| paths_meet(one, other)))
    }

    /// Whether the task may create, change or delete the file at `path`.
    pub fn allows(&self, path: &str) -> bool {
        let options = MatchOptions {
            case_sensitive: true,
            require_literal_separator: true,
            require_literal_leading_dot: false,
        };
        !is_reserved(path) && self.patterns.iter().any(|p| p.matches_with(path, options))
    }

    /// Those of the changed files that the task may not change. A lock file is fine together with
    /// its cause, such as `Cargo.lock` with a `Cargo.toml` that the task may change.
    pub fn outside<'a>(&self, changed: &[&'a str]) -> Vec<&'a str> {
        let allowed = |p: &&&str| self.allows(p);
        let allowed: Vec<&str> = changed.iter().filter(allowed).copied().collect();
        let mut outside = changed.to_vec();
        outside.retain(|p| !allowed.contains(p) && !is_due(p, &allowed));
        outside
    }
}

/// True for a lock file whose cause the task was allowed to change, and did.
fn is_due(path: &str, allowed: &[&str]) -> bool {
    let name = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    LOCK_FILES.iter().any(|(lock, cause)| {
        name(path) == *lock && allowed.iter().any(|other| name(other) == *cause)
    })
}

/// Whether a path is a file by its look, such as `src/a.rs`, and not a folder, such as `api/v1.2`.
fn is_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    ending.is_some_and(|e| e.starts_with(|c: char| c.is_ascii_alphabetic()))
}

/// The part of a glob that stands for any number of folders.
const ANY_DEPTH: &str = "**";

/// Whether two globs, as the parts between `/`, can stand for one path.
fn paths_meet(one: &[String], other: &[String]) -> bool {
    meet(
        one,
        other,
        |part| part == ANY_DEPTH,
        |a, b| names_meet(a, b),
    )
}

/// Whether two parts of globs can stand for one name.
fn names_meet(one: &str, other: &str) -> bool {
    // `[` begins a set of letters or belongs to the name: see [`Scope::new`]. Not worth telling apart.
    if one.contains('[') || other.contains('[') {
        return true;
    }
    let (one, other): (Vec<_>, Vec<_>) = (one.chars().collect(), other.chars().collect());
    let same = |a: &char, b: &char| a == b || *a == '?' || *b == '?';
    meet(&one, &other, |c| *c == '*', same)
}

/// Whether two patterns can stand for one text. A `many` stands for any number of items, also none.
fn meet<T>(
    one: &[T],
    other: &[T],
    many: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
) -> bool {
    // `row[j]`: whether the rest of `one` from the current item on meets `other[j..]`.
    let mut row: Vec<bool> = vec![false; other.len() + 1];
    row[other.len()] = true;
    for j in (0..other.len()).rev() {
        row[j] = many(&other[j]) && row[j + 1];
    }
    for a in one.iter().rev() {
        let below = row.clone();
        row[other.len()] = many(a) && below[other.len()];
        for (j, b) in other.iter().enumerate().rev() {
            row[j] = if many(a) || many(b) {
                below[j] || row[j + 1]
            } else {
                same(a, b) && below[j + 1]
            };
        }
    }
    row[0]
}

/// True for a path in git's own folder or in Lodestone's. Some file systems do not tell capitals
/// from small letters.
pub fn is_reserved(path: &str) -> bool {
    path.split('/')
        .any(|part| RESERVED.iter().any(|r| part.eq_ignore_ascii_case(r)))
}

/// The globs that one with groups stands for: `{a,b}/*.rs` is `a/*.rs` and `b/*.rs`.
pub(crate) fn choices(glob: &str) -> Result<Vec<String>, String> {
    let mut open = vec![glob.to_owned()];
    let mut done = Vec::new();
    while let Some(glob) = open.pop() {
        // The first group that ends has no group inside it.
        let Some(end) = glob.find('}') else {
            if glob.contains('{') {
                return Err("a \"{\" has no \"}\"".into());
            }
            done.push(glob);
            continue;
        };
        let start = glob[..end]
            .rfind('{')
            .ok_or_else(|| "a \"}\" has no \"{\"".to_owned())?;
        for choice in glob[start + 1..end].split(',') {
            open.push(format!("{}{choice}{}", &glob[..start], &glob[end + 1..]));
        }
        if open.len() + done.len() > MAX_CHOICES {
            return Err("its groups have too many choices".into());
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(globs: &[&str]) -> Result<Scope, GlobError> {
        Scope::new(&globs.iter().map(|g| (*g).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn a_scope_allows_what_its_globs_name() {
        for (glob, inside, outside) in [
            ("src/invoice/**", "src/invoice/a/b.rs", "src/invoices.rs"),
            ("src/invoice", "src/invoice/a/b.rs", "src/invoice2/a.rs"),
            ("src/invoice/", "src/invoice/a.rs", "src/a.rs"),
            ("invoice.py", "invoice.py", "lib/invoice.py"),
            ("./docs/**", "docs/a.md", "a.md"),
            ("src/*.rs", "src/a.rs", "src/deep/a.rs"),
            ("**/*.sql", "db/new/1.sql", "db/1.sql.bak"),
            (
                "{src,tests/{unit,e2e}}/*.py",
                "tests/e2e/a.py",
                "tests/a.py",
            ),
            ("app/[id]/*.tsx", "app/[id]/page.tsx", "app/[no]/page.tsx"),
            ("db/[0-9]*.sql", "db/12.sql", "db/a.sql"),
            ("src/.env*", "src/.env.example", ".env"),
        ] {
            let scope = scope(&[glob]).unwrap();
            assert!(scope.allows(inside), "{glob} allows {inside}");
            assert!(!scope.allows(outside), "{glob} refuses {outside}");
        }
        assert!(!scope(&[]).unwrap().allows("a"));
    }

    #[test]
    fn scopes_overlap_when_one_file_could_be_in_both() {
        for (one, other, expected) in [
            ("src/a.rs", "src/a.rs", true),
            ("src/a.rs", "src/b.rs", false),
            ("src/**", "src/deep/a.rs", true),
            ("src", "src/deep/*.rs", true),
            ("src/a", "src/ab", false),
            ("src/*.rs", "src/deep/a.rs", false),
            ("src/*.rs", "src/*_test.rs", true),
            ("src/*.rs", "src/*.sql", false),
            ("**/*.sql", "db/**", true),
            ("**/*.sql", "db/*.py", false),
            ("**/tests/**", "src/**/a.rs", true),
            ("{docs,src}/**", "{tests,src/a}/**", true),
            ("{docs,web}/**", "{tests,src}/**", false),
            ("src/?.rs", "src/a.rs", true),
            ("src/?.rs", "src/ab.rs", false),
            ("**/*.test.ts", "src/a.ts", false),
            ("api/v1.2", "api/v1.2/a.rs", true),
            // Some file systems do not tell these apart.
            ("Src/a.rs", "src/A.rs", true),
            // Not looked at closely, so they count as overlapping.
            ("app/[id]/*.tsx", "app/users/*.tsx", true),
            ("app/[id]/*.tsx", "web/users/*.tsx", false),
        ] {
            let (one, other) = (scope(&["x.md", one]).unwrap(), scope(&[other]).unwrap());
            assert_eq!(one.overlaps(&other), expected, "{one:?} {other:?}");
            assert_eq!(other.overlaps(&one), expected, "{other:?} {one:?}");
        }
        assert!(!scope(&[]).unwrap().overlaps(&scope(&["**"]).unwrap()));
        // Many stars must not take for ever.
        let stars = scope(&[&format!("d/{}x", "**/*a*b*/".repeat(40))]).unwrap();
        assert!(!stars.overlaps(&scope(&[&format!("e{}", "/a".repeat(200))]).unwrap()));
    }

    #[test]
    fn git_and_lodestone_are_never_in_scope() {
        let everything = scope(&["**", "**/*", ".git/**", ".lodestone/**"]).unwrap();
        assert!(everything.allows("a/b"));
        assert!(everything.allows(".gitignore"));
        for path in [
            ".git/config",
            ".lodestone/docs/PRD.md",
            "sub/.GIT/hooks/x",
            ".git",
        ] {
            assert!(!everything.allows(path), "{path}");
        }
    }

    #[test]
    fn a_broken_glob_is_explained() {
        for glob in ["src/[a", "src/{a,b", "src/a}", "src/***", "src/a**"] {
            let error = scope(&["fine.rs", glob]).unwrap_err();
            assert_eq!(error.glob, glob);
            assert!(!error.reason.is_empty());
        }
        let bomb = "{a,b}".repeat(40);
        assert!(scope(&[&bomb]).unwrap_err().reason.contains("too many"));
    }
}
