//! What a merge brings, sorted by what a person has to look at. Git counts it; no model says it.

use serde::{Deserialize, Serialize};

use crate::enums::ParseEnumError;

string_enum! {
    /// What happened to a file.
    pub enum FileChange {
        /// It was not there before.
        New => "new",
        /// It is different.
        Changed => "changed",
        /// It is gone.
        Deleted => "deleted",
    }
}

string_enum! {
    /// What sort of file it is, by its name.
    pub enum FileSort {
        /// It changes a database.
        Migration => "migration",
        /// It says how the program runs.
        Config => "config",
        /// It names the libraries that are used.
        Dependencies => "dependencies",
        /// It tests something.
        Test => "test",
        /// It is written for people.
        Text => "text",
        /// Everything else.
        Code => "code",
    }
}

/// Files that name libraries, or their exact versions.
const DEPENDENCIES: [&str; 18] = [
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "libs.versions.toml",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "cargo.toml",
    "cargo.lock",
    "go.mod",
    "go.sum",
    "requirements.txt",
    "pyproject.toml",
    "poetry.lock",
    "gemfile",
    "gemfile.lock",
    "composer.json",
];

impl FileSort {
    /// The sort of a path, which has `/` between its folders.
    pub fn of(path: &str) -> Self {
        let path = path.to_lowercase();
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let is_in = |names: &[&str]| folders.split('/').any(|f| names.contains(&f));
        let ends = |ends: &[&str]| ends.iter().any(|e| name.ends_with(e));
        if is_in(&["migration", "migrations", "changelog", "migrate"]) {
            Self::Migration
        } else if DEPENDENCIES.contains(&name) {
            Self::Dependencies
        } else if is_in(&["test", "tests", "__tests__", "spec", "e2e"])
            || name.contains(".test.")
            || name.contains(".spec.")
            || name.contains("_test.")
        {
            Self::Test
        } else if ends(&[".md", ".adoc", ".rst"]) {
            Self::Text
        } else if ends(&[".yml", ".yaml", ".properties", ".toml", ".ini", ".conf"])
            || name.starts_with(".env")
            || name.starts_with("dockerfile")
        {
            Self::Config
        } else {
            Self::Code
        }
    }
}

/// One file that a merge changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct BroughtFile {
    /// Its path in the project.
    pub path: String,
    /// What happened to it.
    pub change: FileChange,
    /// What sort of file it is.
    pub sort: FileSort,
    /// Lines that came.
    pub added: u32,
    /// Lines that went.
    pub removed: u32,
}

impl BroughtFile {
    /// A file, sorted by its name.
    pub fn new(path: &str, change: FileChange, added: u32, removed: u32) -> Self {
        Self {
            path: path.to_owned(),
            change,
            sort: FileSort::of(path),
            added,
            removed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_sorted_by_its_name() {
        for (path, sort) in [
            (
                "src/main/resources/db/migration/V7__rates.sql",
                FileSort::Migration,
            ),
            ("pom.xml", FileSort::Dependencies),
            ("app/Cargo.toml", FileSort::Dependencies),
            ("src/test/java/RateTest.java", FileSort::Test),
            ("src/rate.test.ts", FileSort::Test),
            ("src/main/resources/application.yml", FileSort::Config),
            (".env.example", FileSort::Config),
            ("docs/rates.md", FileSort::Text),
            ("src/main/java/Rate.java", FileSort::Code),
        ] {
            assert_eq!(FileSort::of(path), sort, "{path}");
        }
    }
}
