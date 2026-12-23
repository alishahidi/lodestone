//! Sets up the guard of a session: the programs that Claude Code asks, and what they may allow.

use std::path::{Path, PathBuf};

use lodestone_domain::{Project, Task};
use lodestone_guard::{settings, Rules, Unsure, HOOK_PROGRAM};
use lodestone_mcp::{config, PERMISSION_TOOL, SERVER, SERVER_PROGRAM};
use lodestone_runner::RunSpec;
use serde_json::{Map, Value};

/// The programs of Lodestone that Claude Code starts during a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programs {
    hook: PathBuf,
    server: PathBuf,
}

/// How the files end that a session is watched with. They stand beside its log.
pub(crate) const WATCH_FILES: [&str; 3] = ["rules.json", "mcp.json", "advice.txt"];

/// What a session is given besides its task.
pub(crate) struct Given<'a> {
    /// The database that Lodestone's tools use.
    pub(crate) db: &'a Path,
    /// The MCP servers of the user's library, by name.
    pub(crate) servers: Map<String, Value>,
}

/// The files that one session is watched with. They go when it ends.
#[derive(Debug)]
pub(crate) struct Watched {
    files: [PathBuf; 3],
}

impl Watched {
    /// Where the hook looks for a message to the session.
    pub(crate) fn advice(&self) -> &Path {
        &self.files[2]
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        for file in &self.files {
            let removed = std::fs::remove_file(file);
            // There is seldom a message, and the hook takes it away.
            if let Err(e) = removed.or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            }) {
                tracing::warn!(error = %e, "a file of a session was not removed");
            }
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
            server: find(SERVER_PROGRAM)?,
        })
    }

    /// Puts the session under the guard and gives it Lodestone's tools and those of the library.
    /// `log` is the log of its run, which its files stand beside.
    pub(crate) fn watch(
        &self,
        spec: &mut RunSpec,
        project: &Project,
        task: &Task,
        log: &Path,
        given: Given<'_>,
    ) -> std::io::Result<Watched> {
        let watched = Watched {
            files: WATCH_FILES.map(|end| log.with_extension(end)),
        };
        let [path, tools, advice] = &watched.files;
        let rules = Rules {
            advice: Some(advice.clone()),
            folder: real(&spec.cwd),
            own: real(Path::new(&project.root_path)),
            scope: task.scope_paths.clone(),
            denylist: project.settings.bash_denylist.clone(),
            unsure: if project.settings.full_autonomy {
                Unsure::Allow
            } else {
                Unsure::Ask
            },
        };
        rules.save(path)?;
        let config = config(&self.server, given.db, &task.id, path, given.servers);
        std::fs::write(tools, config)?;
        spec.settings = Some(settings(&self.hook, path));
        if rules.unsure == Unsure::Ask {
            spec.permission_tool = Some(PERMISSION_TOOL.to_owned());
        }
        spec.mcp_config = Some(tools.clone());
        spec.allowed_tools.push(format!("mcp__{SERVER}"));
        Ok(watched)
    }
}

/// The folder as programs name it, without links. Windows writes such a path in a way of its own.
fn real(folder: &Path) -> PathBuf {
    if cfg!(windows) {
        return folder.to_owned();
    }
    folder.canonicalize().unwrap_or_else(|_| folder.to_owned())
}
