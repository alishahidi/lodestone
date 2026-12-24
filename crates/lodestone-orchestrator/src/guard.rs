//! Sets up the guard of a session: the programs that Claude Code asks, and what they may allow.

use std::path::{Path, PathBuf};

use lodestone_domain::{Project, Task};
use lodestone_git::{copied, values_of_copies};
pub use lodestone_guard::{rule_for, Rules};
use lodestone_guard::{settings, Unsure, HOOK_PROGRAM};
use lodestone_library::SessionLibrary;
use lodestone_mcp::{config, PERMISSION_TOOL, SERVER, SERVER_PROGRAM};
use lodestone_runner::{Hidden, RunSpec};
use serde_json::{Map, Value};

/// The programs of Lodestone that Claude Code starts during a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programs {
    hook: PathBuf,
    server: PathBuf,
}

/// How the files end that a session is watched with. They stand beside its log.
pub(crate) const WATCH_FILES: [&str; 4] = ["rules.json", "mcp.json", "advice.txt", "told.txt"];

/// Where the rules of a session are, beside its log.
pub fn rules_beside(log: &Path) -> PathBuf {
    log.with_extension(WATCH_FILES[0])
}

/// How the folder with what the library gives to a task ends. It stands beside the logs, and is always the same for one
/// task: a session that goes on looks for the files of a skill where they were.
pub(crate) const SKILLS_FOLDER: &str = "library";

/// The tool that opens a skill.
const SKILL_TOOL: &str = "Skill";

/// What a session is given besides its task.
pub(crate) struct Given {
    /// The database that Lodestone's tools use.
    pub(crate) db: PathBuf,
    /// The MCP servers of the user's library, by name.
    pub(crate) servers: Map<String, Value>,
    /// The rules, skills and everything else of the library for this task.
    pub(crate) library: SessionLibrary,
}

/// The files that one session is watched with. They go when it ends.
#[derive(Debug)]
pub(crate) struct Watched {
    files: [PathBuf; 4],
    skills: PathBuf,
}

impl Watched {
    /// Where the hook looks for a message to the session.
    pub(crate) fn advice(&self) -> &Path {
        &self.files[2]
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        remove_skills(&self.skills);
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

/// Removes the folder with the skills of a task, when there is one.
pub(crate) fn remove_skills(folder: &Path) {
    match std::fs::remove_dir_all(folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(folder = %folder.display(), error = %e, "the skills of a session were not removed");
        }
        _ => {}
    }
}

/// The program with which the user opens a task in a terminal.
const TERMINAL_PROGRAM: &str = "lodestone";

/// The folder of the program that runs now. The others stand beside it.
fn own_folder() -> Result<PathBuf, String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = own.parent().unwrap_or(Path::new("."));
    // Tests run one folder below the programs.
    let is_test = folder.ends_with("deps");
    let folder = folder.parent().filter(|_| is_test).unwrap_or(folder);
    Ok(folder.to_owned())
}

fn find_part(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let path = folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if path.is_file() {
        return Ok(path);
    }
    Err(format!(
        "A part of Lodestone is missing: {}. Install Lodestone again.",
        path.display()
    ))
}

/// The copied files that no session may read: those of the settings, and older ones that are still in the folder.
fn closed_in(project: &Project, folder: &Path) -> Vec<String> {
    let mut closed = project.settings.copied_files.clone();
    let left = copied(folder);
    closed.extend(
        left.into_iter()
            .filter(|f| !project.settings.copied_files.contains(f)),
    );
    closed
}

impl Programs {
    /// The program that opens a task in a terminal.
    pub fn terminal() -> Result<PathBuf, String> {
        find_part(&own_folder()?, TERMINAL_PROGRAM)
    }

    /// Finds the programs next to the one that runs now. The error says what is missing: Claude Code
    /// would go on without a word when it cannot start one.
    pub fn find() -> Result<Self, String> {
        Self::in_folder(&own_folder()?)
    }

    /// Finds the programs in a folder.
    pub fn in_folder(folder: &Path) -> Result<Self, String> {
        Ok(Self {
            hook: find_part(folder, HOOK_PROGRAM)?,
            server: find_part(folder, SERVER_PROGRAM)?,
        })
    }

    /// The settings that make Claude Code ask the guard with these rules.
    pub(crate) fn settings(&self, rules: &Path) -> String {
        settings(&self.hook, rules)
    }

    /// Puts a session that the user starts in their own folder under the guard: the settings for it, and the file with its
    /// rules, which the caller removes at the end. What nobody can judge is asked in the terminal.
    pub fn guard_own(
        &self,
        folder: &Path,
        project: Option<&Project>,
        data_dir: &Path,
        session: &str,
    ) -> std::io::Result<(String, PathBuf)> {
        let settings = project.map(|p| p.settings.clone()).unwrap_or_default();
        let rules = Rules {
            folder: real(folder),
            scope: vec!["**".into()],
            denylist: settings.bash_denylist,
            allowed: settings.always_allowed,
            closed: settings.copied_files,
            unsure: Unsure::Ask,
            ..Rules::default()
        };
        let path = data_dir.join("own").join(format!("{session}.rules.json"));
        rules.save(&path)?;
        Ok((self.settings(&path), path))
    }

    /// Puts the session under the guard and gives it Lodestone's tools and those of the library.
    /// `log` is the log of its run, which its files stand beside.
    pub(crate) fn watch(
        &self,
        spec: &mut RunSpec,
        project: &Project,
        task: &Task,
        log: &Path,
        given: Given,
    ) -> std::io::Result<Watched> {
        let watched = Watched {
            files: WATCH_FILES.map(|end| log.with_extension(end)),
            skills: log.with_file_name(format!("{}.{SKILLS_FOLDER}", task.id)),
        };
        let [path, tools, advice, told] = &watched.files;
        let rules = Rules {
            advice: Some(advice.clone()),
            folder: real(&spec.cwd),
            own: real(Path::new(&project.root_path)),
            scope: task.scope_paths.clone(),
            denylist: project.settings.bash_denylist.clone(),
            allowed: project.settings.always_allowed.clone(),
            closed: closed_in(project, &spec.cwd),
            unsure: if project.settings.full_autonomy {
                Unsure::Allow
            } else {
                Unsure::Ask
            },
            path_rules: given.library.path_rules().to_vec(),
            told: Some(told.clone()),
        };
        rules.save(path)?;
        // Claude Code itself keeps these from its tools that search.
        let closed = rules.closed.iter();
        spec.disallowed_tools
            .extend(closed.map(|file| format!("Read(**/{file})")));
        spec.hidden = Hidden(values_of_copies(&spec.cwd));
        // What an earlier session left can be of an older library.
        remove_skills(&watched.skills);
        let written = given.library.write(&watched.skills);
        let written = written.map_err(std::io::Error::other)?;
        spec.append_system_prompt_file = written.instructions;
        spec.plugin = written.plugin;
        spec.more_folders.extend(written.documents);
        // Without a list the session has every tool.
        let has_tool = spec.tools.is_empty() || spec.tools.iter().any(|t| t == SKILL_TOOL);
        if given.library.need_tool() && !has_tool {
            spec.tools.push(SKILL_TOOL.to_owned());
        }
        let config = config(&self.server, &given.db, &task.id, path, given.servers);
        std::fs::write(tools, config)?;
        spec.settings = Some(self.settings(path));
        if rules.unsure == Unsure::Ask {
            spec.permission_tool = Some(PERMISSION_TOOL.to_owned());
        }
        spec.mcp_config = Some(tools.clone());
        spec.allowed_tools.push(format!("mcp__{SERVER}"));
        Ok(watched)
    }
}

/// The folder as programs name it, without links. Windows writes such a path in a way of its own.
pub(crate) fn real(folder: &Path) -> PathBuf {
    if cfg!(windows) {
        return folder.to_owned();
    }
    folder.canonicalize().unwrap_or_else(|_| folder.to_owned())
}
