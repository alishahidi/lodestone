//! The rules in the folder above a project. Some people keep them there for several repositories.

use std::path::{Path, PathBuf};

use crate::look::{AGENTS_FILE, CLAUDE_FILE};

/// The nearest folder above a project that has rules for Claude Code. The home folder is none: every session reads
/// `~/.claude` by itself, and it is about everything that the user does.
pub fn folder_above(project: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let above = project.ancestors().skip(1);
    let mut above = above.take_while(|folder| Some(*folder) != home && folder.parent().is_some());
    above.find(|folder| has_rules(folder)).map(Path::to_owned)
}

fn has_rules(folder: &Path) -> bool {
    let is_file = |name: &str| folder.join(name).is_file();
    is_file(CLAUDE_FILE) || is_file(AGENTS_FILE) || folder.join(".claude").is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_nearest_folder_with_rules_counts_and_the_home_folder_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let project = home.join("code/acme/billing-api");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir(home.join(".claude")).unwrap();
        // Its own rules are not above it.
        fs::write(project.join("CLAUDE.md"), "Own.").unwrap();
        let found = || folder_above(&project, Some(home));
        assert_eq!(found(), None);
        fs::create_dir(home.join("code/.claude")).unwrap();
        assert_eq!(found(), Some(home.join("code")));
        fs::write(home.join("code/acme/AGENTS.md"), "Ours.").unwrap();
        assert_eq!(found(), Some(home.join("code/acme")));
    }
}
