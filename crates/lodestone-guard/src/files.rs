//! Which files a session may change, and which it changed although it may not.

use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_domain::scope::Scope;

use crate::bash::tidy;
use crate::Rules;

/// Why the file at `path` may not be changed, if so.
pub(crate) fn refuse_change(path: &Path, cwd: &Path, rules: &Rules) -> Result<(), String> {
    let folder = real(&rules.folder);
    let full = real(&cwd.join(path));
    let Ok(inside) = full.strip_prefix(&folder) else {
        return Err(format!(
            "{} is outside the folder of this task. Work only in {}.",
            path.display(),
            rules.folder.display()
        ));
    };
    let inside = with_slashes(inside);
    let scope = Scope::new(&rules.scope).map_err(|e| e.to_string())?;
    if scope.allows(&inside) {
        return Ok(());
    }
    Err(format!(
        "{inside} is outside the task's paths ({}). Change only files in these paths. If the task \
         cannot be done there, do not work around it: change nothing more and say what is missing.",
        rules.scope.join(", ")
    ))
}

/// The changed files in the folder that the task may not change.
pub(crate) fn changed_outside(rules: &Rules) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["-c", "core.fsmonitor=false", "--no-optional-locks"])
        .args(["status", "--porcelain", "-z", "--no-renames", "-uall"])
        .current_dir(&rules.folder)
        .output()
        .map_err(|e| format!("git could not be started: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // Two letters for what happened, a space, and the path.
    let paths: Vec<&str> = text.split('\0').filter_map(|line| line.get(3..)).collect();
    let scope = Scope::new(&rules.scope).map_err(|e| e.to_string())?;
    let outside = scope.outside(&paths);
    Ok(outside.into_iter().map(str::to_owned).collect())
}

pub(crate) fn with_slashes(path: &Path) -> String {
    let parts = path.components().map(|c| c.as_os_str().to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}

/// Most links after each other. Linux follows as many.
const MAX_LINKS: usize = 40;

/// The path with every link in it followed, as far as it exists.
pub(crate) fn real(path: &Path) -> PathBuf {
    let mut path = path.to_owned();
    for _ in 0..MAX_LINKS {
        match follow(&path) {
            Ok(real) => return real,
            Err(next) => path = next,
        }
    }
    path
}

/// The real path, or the path after one more link that leads to something that does not exist yet.
fn follow(path: &Path) -> Result<PathBuf, PathBuf> {
    let mut rest = Vec::new();
    let mut known = path;
    let whole = |start: PathBuf, rest: &[std::ffi::OsString]| {
        tidy(&rest.iter().rev().fold(start, |path, part| path.join(part)))
    };
    loop {
        if let Ok(real) = known.canonicalize() {
            return Ok(whole(real, &rest));
        }
        // A link to a file that does not exist yet leads there all the same.
        if let Ok(target) = std::fs::read_link(known) {
            let from = known.parent().unwrap_or(known);
            return Err(whole(from.join(target), &rest));
        }
        let (Some(folder), Some(name)) = (known.parent(), known.components().next_back()) else {
            return Ok(tidy(path));
        };
        rest.push(name.as_os_str().to_owned());
        known = folder;
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_change_must_be_inside_the_scope_also_through_links() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("T");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::create_dir(dir.path().join("own")).unwrap();
        std::os::unix::fs::symlink("../../own", folder.join("src/link")).unwrap();
        std::os::unix::fs::symlink("../../own/new.rs", folder.join("src/new.rs")).unwrap();
        std::os::unix::fs::symlink("new.rs", folder.join("src/two.rs")).unwrap();
        std::os::unix::fs::symlink("round.rs", folder.join("src/round.rs")).unwrap();
        let rules = Rules {
            folder: folder.clone(),
            scope: vec!["src/**".into()],
            ..Rules::default()
        };
        let try_it = |path: &str| refuse_change(Path::new(path), &folder, &rules);
        for fine in ["src/a.rs", "./src/deep/er/b.rs", "src/../src/a.rs"] {
            assert_eq!(try_it(fine), Ok(()), "{fine}");
        }
        let full = folder.join("src/a.rs");
        assert_eq!(refuse_change(&full, dir.path(), &rules), Ok(()));
        for (bad, why) in [
            ("main.rs", "outside the task's paths"),
            ("src/../main.rs", "outside the task's paths"),
            (".git/config", "outside the task's paths"),
            ("../own/a.rs", "outside the folder"),
            ("src/link/a.rs", "outside the folder"),
            ("src/new.rs", "outside the folder"),
            ("src/two.rs", "outside the folder"),
            ("/etc/hosts", "outside the folder"),
        ] {
            assert!(try_it(bad).unwrap_err().contains(why), "{bad}");
        }
    }
}
