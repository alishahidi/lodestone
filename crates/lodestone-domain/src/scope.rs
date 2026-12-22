//! Which files a task may change.

use glob::{MatchOptions, Pattern};

/// Most globs one glob with groups may stand for.
const MAX_CHOICES: usize = 256;

/// Folders no task may touch, whatever its scope says.
const RESERVED: [&str; 2] = [".git", ".lodestone"];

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
}

impl Scope {
    /// Reads the globs. Paths are relative to the project and use `/`.
    pub fn new(globs: &[String]) -> Result<Self, GlobError> {
        let mut patterns = Vec::new();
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
            }
        }
        Ok(Self { patterns })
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
}

/// True for a path in git's own folder or in Lodestone's. Some file systems do not tell capitals
/// from small letters.
pub fn is_reserved(path: &str) -> bool {
    path.split('/')
        .any(|part| RESERVED.iter().any(|r| part.eq_ignore_ascii_case(r)))
}

/// The globs that one with groups stands for: `{a,b}/*.rs` is `a/*.rs` and `b/*.rs`.
fn choices(glob: &str) -> Result<Vec<String>, String> {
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
