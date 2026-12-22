//! Checks that a task changed only the files it may change.

use lodestone_domain::scope::{GlobError, Scope};
use lodestone_domain::verify::{Check, CheckKind, CheckStatus};
use lodestone_git::Change;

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

/// Compares the changes with a task's globs.
pub fn check_scope(globs: &[String], changes: &[Change]) -> Result<Check, GlobError> {
    let scope = Scope::new(globs)?;
    if changes.is_empty() {
        let why = "Nothing was changed.";
        return Ok(Check::new(CheckKind::Scope, CheckStatus::Failed, why));
    }
    let allowed: Vec<&str> = changes
        .iter()
        .map(|c| c.path.as_str())
        .filter(|p| scope.allows(p))
        .collect();
    let mut problems = Vec::new();
    for change in changes {
        let path = change.path.as_str();
        if change.is_repository {
            problems.push(format!(
                "{path} is a git repository of its own. Its files would be lost."
            ));
        } else if !allowed.contains(&path) && !is_due(path, &allowed) {
            problems.push(format!("{path} is outside the task's paths. Undo it."));
        }
    }
    let files = match changes.len() {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    };
    let globs = globs.join(", ");
    Ok(if problems.is_empty() {
        let detail = format!("{files}, all inside {globs}");
        Check::new(CheckKind::Scope, CheckStatus::Passed, detail)
    } else {
        let detail = format!("{} of {files} must not change.", problems.len());
        let lines = format!("{}\nThe task's paths: {globs}", problems.join("\n"));
        Check::new(CheckKind::Scope, CheckStatus::Failed, detail).with_output(lines)
    })
}

/// True for a lock file whose cause the task was allowed to change, and did.
fn is_due(path: &str, allowed: &[&str]) -> bool {
    let name = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    LOCK_FILES.iter().any(|(lock, cause)| {
        name(path) == *lock && allowed.iter().any(|other| name(other) == *cause)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lodestone_git::ChangeKind;

    fn check(globs: &[&str], paths: &[&str]) -> Check {
        let globs: Vec<_> = globs.iter().map(|g| (*g).to_owned()).collect();
        let changes: Vec<_> = paths
            .iter()
            .map(|path| Change {
                path: (*path).to_owned(),
                kind: ChangeKind::Deleted,
                is_repository: path.contains("vendor"),
            })
            .collect();
        check_scope(&globs, &changes).expect("the globs are right")
    }

    #[test]
    fn every_change_is_inside_or_named() {
        let fine = check(&["src/**"], &["src/a.rs", "src/b/c.rs"]);
        assert_eq!(fine.status, CheckStatus::Passed);
        assert_eq!(fine.detail, "2 files, all inside src/**");

        let bad = check(
            &["src/**"],
            &["src/a.rs", "main.rs", ".lodestone/docs/PRD.md"],
        );
        assert_eq!(bad.status, CheckStatus::Failed);
        assert_eq!(bad.detail, "2 of 3 files must not change.");
        let lines = bad.output.unwrap();
        assert!(lines.contains("main.rs is outside") && lines.contains("PRD.md is outside"));
        assert!(!lines.contains("src/a.rs"));
    }

    #[test]
    fn no_change_is_no_work() {
        assert_eq!(check(&["src/**"], &[]).status, CheckStatus::Failed);
    }

    #[test]
    fn a_lock_file_goes_with_its_cause() {
        let scope = &["crates/rates/**"][..];
        let both = ["crates/rates/Cargo.toml", "Cargo.lock"];
        assert_eq!(check(scope, &both).status, CheckStatus::Passed);
        let alone = ["crates/rates/a.rs", "Cargo.lock"];
        assert_eq!(check(scope, &alone).status, CheckStatus::Failed);
        let foreign = ["crates/web/Cargo.toml", "crates/rates/a.rs", "Cargo.lock"];
        assert_eq!(
            check(scope, &foreign).detail,
            "2 of 3 files must not change."
        );
    }

    #[test]
    fn a_repository_inside_is_refused_also_inside_the_scope() {
        let check = check(&["src/**"], &["src/vendor/lib"]);
        assert!(check.output.unwrap().contains("repository of its own"));
    }
}
