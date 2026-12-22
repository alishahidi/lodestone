//! Sets up the guard of a session: the programs that Claude Code asks, and what they may allow.

use std::path::{Path, PathBuf};

use lodestone_domain::{Project, Task};
use lodestone_guard::{settings, Rules, Unsure, HOOK_PROGRAM};
use lodestone_runner::RunSpec;

/// The programs of Lodestone that Claude Code starts during a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programs {
    hook: PathBuf,
}

/// The files that one session is watched with. They go when it ends.
#[derive(Debug)]
pub(crate) struct Watched {
    rules: PathBuf,
}

impl Drop for Watched {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_file(&self.rules) {
            tracing::warn!(error = %e, "the rules of a session were not removed");
        }
    }
}

impl Programs {
    /// Finds the programs next to the one that runs now. The error says what is missing: Claude Code
    /// would go on without a word when it cannot start one.
    pub fn find() -> Result<Self, String> {
        let own = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut folder = own.parent().unwrap_or(Path::new("."));
        // Tests run one folder below the programs.
        if folder.ends_with("deps") {
            folder = folder.parent().unwrap_or(folder);
        }
        Self::in_folder(folder)
    }

    /// Finds the programs in a folder.
    pub fn in_folder(folder: &Path) -> Result<Self, String> {
        let find = |name: &str| {
            let path = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            if path.is_file() {
                return Ok(path);
            }
            Err(format!(
                "A part of Lodestone is missing: {}. Install Lodestone again.",
                path.display()
            ))
        };
        Ok(Self {
            hook: find(HOOK_PROGRAM)?,
        })
    }

    /// Puts the session under the guard. `log` is the log of its run, which its files stand beside.
    pub(crate) fn watch(
        &self,
        spec: &mut RunSpec,
        project: &Project,
        task: &Task,
        log: &Path,
    ) -> std::io::Result<Watched> {
        let rules = Rules {
            folder: real(&spec.cwd),
            own: real(Path::new(&project.root_path)),
            scope: task.scope_paths.clone(),
            denylist: project.settings.bash_denylist.clone(),
            unsure: if project.settings.full_autonomy {
                Unsure::Allow
            } else {
                Unsure::Refuse
            },
        };
        let path = log.with_extension("rules.json");
        rules.save(&path)?;
        spec.settings = Some(settings(&self.hook, &path));
        Ok(Watched { rules: path })
    }
}

/// The folder as programs name it, without links. Windows writes such a path in a way of its own.
fn real(folder: &Path) -> PathBuf {
    if cfg!(windows) {
        return folder.to_owned();
    }
    folder.canonicalize().unwrap_or_else(|_| folder.to_owned())
}
