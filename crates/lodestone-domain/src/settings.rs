//! Project settings: models per run kind, turn limits, retries, verify commands.
//!
//! Stored as JSON on the project row. Every field has a default, so settings
//! written by an older version still load.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::enums::{PermissionMode, RunKind, TaskSize};

/// Model aliases in order from cheapest to strongest. The downgrade policy
/// walks this list towards the start.
pub const MODEL_LADDER: &[&str] = &["haiku", "sonnet", "opus", "fable"];

/// What happens near a limit, the same for every budget. Percentages of the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct BudgetRules {
    /// From here on the user is warned, and new runs use a cheaper model.
    pub warn_pct: u8,
    /// From here on nothing new starts.
    pub pause_pct: u8,
    /// Here the runs that go on are stopped.
    pub stop_pct: u8,
    /// Whether new runs use a cheaper model after the warning.
    pub step_down: bool,
}

impl Default for BudgetRules {
    fn default() -> Self {
        Self {
            warn_pct: 70,
            pause_pct: 90,
            stop_pct: 100,
            step_down: true,
        }
    }
}

impl BudgetRules {
    /// Checks the percentages before they are saved. Returns a readable reason if they make no sense.
    pub fn validate(&self) -> Result<(), String> {
        if self.warn_pct == 0 || self.stop_pct > 100 {
            return Err("Use percentages from 1 to 100.".into());
        }
        if self.warn_pct > self.pause_pct || self.pause_pct > self.stop_pct {
            return Err("Warn comes first, then pause, then stop.".into());
        }
        Ok(())
    }
}

/// Commands the verifier runs. `None` means that Lodestone finds the command, an empty text that
/// there is nothing to run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct VerifyCommands {
    /// What makes a new folder ready, before everything else, e.g. `pnpm install && make types`. It takes the place of the
    /// install that Lodestone finds.
    pub setup: Option<String>,
    /// Build command, e.g. `cargo build`.
    pub build: Option<String>,
    /// Test command, e.g. `pnpm test`.
    pub test: Option<String>,
    /// Lint command, e.g. `cargo clippy -- -D warnings`.
    pub lint: Option<String>,
    /// The tests of what this project agrees on with others, e.g. `pnpm test:contract`. They run only when a request
    /// for several projects is checked together.
    pub contract: Option<String>,
}

impl VerifyCommands {
    fn validate(&self) -> Result<(), String> {
        let all = [
            &self.setup,
            &self.build,
            &self.test,
            &self.lint,
            &self.contract,
        ];
        all.into_iter()
            .flatten()
            .try_for_each(|line| one_line(line))
    }
}

/// Checks that a command is one line, because a shell would take a second one as another command, and nobody would see it in
/// the question about trust.
fn one_line(command: &str) -> Result<(), String> {
    if command.trim().contains(['\n', '\r', '\0']) {
        return Err("A command must be one line. Use && between two of them.".into());
    }
    if command.chars().count() > MAX_COMMAND {
        return Err(format!("A command has at most {MAX_COMMAND} characters."));
    }
    Ok(())
}

/// Most characters of a command.
const MAX_COMMAND: usize = 1000;
/// Most files that are copied into the folder of a task, and most variables.
const MAX_COPIED: usize = 50;
/// Variables that a project cannot set.
const OWN_NAMES: [&str; 6] = ["PATH", "HOME", "SHELL", "NODE_OPTIONS", "BASH_ENV", "ENV"];
/// Starts of such names.
const OWN_STARTS: [&str; 6] = ["LODESTONE_", "GIT_", "CLAUDE", "ANTHROPIC_", "LD_", "DYLD_"];
/// Most attempts that a task can have. Each costs a whole session.
pub const MAX_ATTEMPTS: u32 = 10;
/// Most turns that a session can have.
pub const MAX_TURNS: u32 = 1000;
/// Most commands that a project can block.
const MAX_BLOCKED: usize = 100;
/// Most bytes of all of them together. They are one argument of a program, and Linux takes at most 128 KB for one.
const MAX_BLOCKED_TEXT: usize = 50_000;

/// What is wrong with a command that is always blocked, if something is. Claude Code gets all of them in one list with
/// commas between them and brackets around each, so one with such signs would change what the others say.
fn blocked_problem(rule: &str) -> Option<String> {
    if rule.trim().is_empty() {
        return Some("A blocked command cannot be empty.".into());
    }
    let is_bad = |c: char| matches!(c, ',' | '(' | ')') || c.is_control();
    (rule.contains(is_bad) || rule.chars().count() > MAX_COMMAND).then(|| {
        format!("\"{rule}\" cannot be blocked: use one line without commas and brackets, and * for any text.")
    })
}

/// Per-project settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct ProjectSettings {
    /// Model alias or id per run kind.
    pub models: BTreeMap<RunKind, String>,
    /// `--max-turns` per task size.
    pub max_turns: BTreeMap<TaskSize, u32>,
    /// Tasks run at once (1–3).
    pub concurrency: u8,
    /// Attempts before a task goes to `needs_human`.
    pub max_attempts: u32,
    /// Permission mode for execute runs.
    pub permission_mode: PermissionMode,
    /// When true, execute runs use `bypassPermissions`. Off by default.
    pub full_autonomy: bool,
    /// Tools execute runs may use without asking.
    pub allowed_tools: Vec<String>,
    /// Verifier commands.
    pub verify: VerifyCommands,
    /// Files that git ignores, such as `.env`, which each folder of a task gets a copy of.
    pub copied_files: Vec<String>,
    /// More names and values for the environment of the project's programs. `$LODESTONE_PORT` in a value is the task's port.
    pub variables: BTreeMap<String, String>,
    /// Extra bash patterns the hook refuses (on top of the built-in denylist).
    pub bash_denylist: Vec<String>,
    /// Commands that the user always allows in this project, letter for letter.
    pub always_allowed: Vec<String>,
    /// Weight applied to cache-read tokens when counting usage (0.0–1.0).
    pub cache_read_weight: f64,
    /// Run the design review for `ui` tasks.
    pub design_review: bool,
    /// Take Playwright screenshots during design review (needs `dev_server`).
    pub design_screenshots: bool,
    /// Dev server command used for screenshots.
    pub dev_server: Option<String>,
    /// Pages that are photographed, such as `/invoices`. See [`ProjectSettings::pages`].
    pub design_pages: Vec<String>,
    /// Lets research look on the web: it searches, and opens pages. Without it, it reads only the project.
    pub research_web: bool,
    /// Claude Code settings sources to load (`--setting-sources`). Empty means all.
    pub setting_sources: Vec<String>,
    /// Tool calls between drift checks. Zero turns them off.
    pub drift_check_every: u32,
    /// How the project works with branches.
    pub branches: crate::branches::BranchSettings,
}

/// Most pages that one design review looks at. Each is up to three pictures.
pub const MAX_PAGES: usize = 4;

impl ProjectSettings {
    /// The pages for the design review: the first ones that are a path on the dev server, or the start page.
    pub fn pages(&self) -> Vec<String> {
        let all = self.design_pages.iter().map(|p| p.trim());
        // A browser takes `\` for `/`, and leaves out tabs and ends of lines.
        let is_odd = |c: char| c == '\\' || c.is_control();
        let own = all.filter(|p| p.starts_with('/') && !p.starts_with("//") && !p.contains(is_odd));
        let pages: Vec<_> = own.take(MAX_PAGES).map(str::to_owned).collect();
        if pages.is_empty() {
            return vec!["/".into()];
        }
        pages
    }
}

impl Default for ProjectSettings {
    fn default() -> Self {
        let models = BTreeMap::from([
            (RunKind::Route, "haiku".to_owned()),
            (RunKind::Plan, "opus".to_owned()),
            (RunKind::Execute, "sonnet".to_owned()),
            (RunKind::Verify, "haiku".to_owned()),
            (RunKind::Review, "opus".to_owned()),
            (RunKind::Summarize, "haiku".to_owned()),
            (RunKind::Watch, "haiku".to_owned()),
            (RunKind::Research, "sonnet".to_owned()),
            (RunKind::Propose, "sonnet".to_owned()),
        ]);
        let max_turns = BTreeMap::from([
            (TaskSize::Xs, 15),
            (TaskSize::S, 30),
            (TaskSize::M, 60),
            (TaskSize::L, 100),
        ]);
        Self {
            models,
            max_turns,
            concurrency: 1,
            max_attempts: 2,
            permission_mode: PermissionMode::AcceptEdits,
            full_autonomy: false,
            allowed_tools: [
                "Read",
                "Edit",
                "Write",
                "MultiEdit",
                "Glob",
                "Grep",
                "Bash",
                "TodoWrite",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            verify: VerifyCommands::default(),
            copied_files: Vec::new(),
            variables: BTreeMap::new(),
            bash_denylist: Vec::new(),
            always_allowed: Vec::new(),
            cache_read_weight: 0.1,
            design_review: true,
            design_screenshots: false,
            dev_server: None,
            design_pages: Vec::new(),
            research_web: true,
            setting_sources: vec!["project".to_owned(), "local".to_owned()],
            drift_check_every: 15,
            branches: Default::default(),
        }
    }
}

impl ProjectSettings {
    /// Checks that the settings make sense before they are saved. Returns a readable reason if not.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=3).contains(&self.concurrency) {
            return Err("Tasks at once must be 1, 2 or 3.".into());
        }
        if self.max_attempts == 0 {
            return Err("A task needs at least one attempt.".into());
        }
        if self.max_attempts > MAX_ATTEMPTS {
            return Err(format!("A task has at most {MAX_ATTEMPTS} attempts."));
        }
        if self.max_turns.values().any(|t| *t > MAX_TURNS) {
            return Err(format!("A session has at most {MAX_TURNS} turns."));
        }
        self.verify.validate()?;
        self.validate_folder()?;
        self.branches.validate()?;
        self.dev_server.as_deref().map_or(Ok(()), one_line)?;
        if self.always_allowed.len() > MAX_BLOCKED {
            return Err(format!(
                "At most {MAX_BLOCKED} commands can always be allowed. Remove one in the settings."
            ));
        }
        self.always_allowed
            .iter()
            .try_for_each(|rule| one_line(rule))?;
        if self.bash_denylist.len() > MAX_BLOCKED {
            return Err(format!("At most {MAX_BLOCKED} commands can be blocked."));
        }
        if self.bash_denylist.iter().map(String::len).sum::<usize>() > MAX_BLOCKED_TEXT {
            return Err(
                "The blocked commands are too long together. Use shorter ones with *.".into(),
            );
        }
        if let Some(why) = self.bash_denylist.iter().find_map(|r| blocked_problem(r)) {
            return Err(why);
        }
        if self.max_turns.values().any(|t| *t == 0) {
            return Err("A run needs at least one turn.".into());
        }
        if !(0.0..=1.0).contains(&self.cache_read_weight) {
            return Err("The weight of cache reads must be between 0 and 1.".into());
        }
        let model_name = |m: &String| {
            m.starts_with(|c: char| c.is_ascii_alphanumeric()) && !m.contains(char::is_whitespace)
        };
        // A value that starts with "-" would be read by `claude` as an option.
        if let Some(bad) = self.models.values().find(|m| !model_name(m)) {
            return Err(format!("\"{bad}\" is not a model name."));
        }
        if self
            .setting_sources
            .iter()
            .any(|s| s.starts_with('-') || s.is_empty())
            || self
                .allowed_tools
                .iter()
                .any(|t| t.starts_with('-') || t.is_empty())
        {
            return Err("Tools and setting sources need a name.".into());
        }
        Ok(())
    }

    /// Checks the files and the variables that a task's folder gets.
    fn validate_folder(&self) -> Result<(), String> {
        if self.copied_files.len() > MAX_COPIED || self.variables.len() > MAX_COPIED {
            return Err(format!(
                "At most {MAX_COPIED} files and {MAX_COPIED} variables."
            ));
        }
        let is_bad = |part: &str| matches!(part, "" | "." | ".." | ".git");
        let bad = |f: &&String| {
            f.contains(['\\', '*', '?', ':', ',', '(', ')', '[', '{'])
                || f.contains(char::is_control)
                || f.split('/').any(is_bad)
        };
        if let Some(bad) = self.copied_files.iter().find(bad) {
            return Err(format!(
                "\"{bad}\" cannot be copied. Name one file inside the project, such as .env or config/local.json."
            ));
        }
        let is_name = |n: &str| {
            !n.starts_with(|c: char| c.is_ascii_digit())
                && !n.is_empty()
                && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        for (name, value) in &self.variables {
            let upper = name.to_ascii_uppercase();
            if !is_name(name) {
                return Err(format!(
                    "\"{name}\" is no name for a variable. Use letters, digits and _."
                ));
            }
            // They could turn off the guard, or lead Claude Code and git somewhere else.
            if OWN_NAMES.contains(&upper.as_str())
                || OWN_STARTS.iter().any(|s| upper.starts_with(s))
            {
                return Err(format!(
                    "{name} is not yours to set here: Lodestone, git or Claude Code use it."
                ));
            }
            if value.contains(char::is_control) || value.chars().count() > MAX_COMMAND {
                return Err(format!(
                    "The value of {name} must be one line with at most {MAX_COMMAND} characters."
                ));
            }
        }
        Ok(())
    }

    /// Model for a run kind, falling back to the default table.
    pub fn model_for(&self, kind: RunKind) -> String {
        self.models
            .get(&kind)
            .cloned()
            .or_else(|| Self::default().models.get(&kind).cloned())
            .unwrap_or_else(|| "sonnet".to_owned())
    }

    /// `--max-turns` for a task size, falling back to the default table.
    pub fn max_turns_for(&self, size: TaskSize) -> u32 {
        self.max_turns
            .get(&size)
            .copied()
            .or_else(|| Self::default().max_turns.get(&size).copied())
            .unwrap_or(60)
    }

    /// Concurrency clamped to the supported range 1–3.
    pub fn effective_concurrency(&self) -> u8 {
        self.concurrency.clamp(1, 3)
    }

    /// Permission mode actually used by execute runs.
    pub fn execute_permission_mode(&self) -> PermissionMode {
        if self.full_autonomy {
            PermissionMode::BypassPermissions
        } else {
            self.permission_mode
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let s = ProjectSettings::default();
        assert_eq!(s.model_for(RunKind::Route), "haiku");
        assert_eq!(s.model_for(RunKind::Execute), "sonnet");
        assert_eq!(s.model_for(RunKind::Plan), "opus");
        assert_eq!(s.max_turns_for(TaskSize::Xs), 15);
        assert_eq!(s.max_turns_for(TaskSize::L), 100);
        assert_eq!(s.max_attempts, 2);
        assert!(!s.full_autonomy);
        assert_eq!(s.execute_permission_mode(), PermissionMode::AcceptEdits);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let s: ProjectSettings = serde_json::from_str(r#"{"concurrency": 9}"#).unwrap();
        assert_eq!(s.effective_concurrency(), 3);
        assert_eq!(s.model_for(RunKind::Summarize), "haiku");
    }

    #[test]
    fn missing_map_entry_falls_back() {
        let s: ProjectSettings = serde_json::from_str(r#"{"models": {}}"#).unwrap();
        assert_eq!(s.model_for(RunKind::Review), "opus");
    }

    #[test]
    fn validation_names_the_problem() {
        assert_eq!(ProjectSettings::default().validate(), Ok(()));
        type Change = fn(&mut ProjectSettings);
        let broken: [(Change, &str); 15] = [
            (|s| s.concurrency = 200, "at once"),
            (|s| s.max_attempts = 0, "attempt"),
            (|s| s.max_attempts = 11, "at most 10"),
            (
                |s| {
                    s.max_turns.insert(TaskSize::S, 1001);
                },
                "at most 1000",
            ),
            (|s| s.verify.test = Some("a\nb".into()), "one line"),
            (
                |s| s.dev_server = Some("npm run dev\nsh x".into()),
                "one line",
            ),
            (
                |s| s.bash_denylist = vec!["ü".repeat(900); 90],
                "too long together",
            ),
            (|s| s.verify.lint = Some("a".repeat(1001)), "1000"),
            (|s| s.bash_denylist = vec![" ".into()], "empty"),
            (|s| s.bash_denylist = vec!["a) b".into()], "brackets"),
            (|s| s.bash_denylist = vec!["a".into(); 101], "At most 100"),
            (|s| s.cache_read_weight = -1000.0, "weight"),
            (|s| s.cache_read_weight = f64::NAN, "weight"),
            (
                |s| {
                    let model = "--dangerously-skip-permissions".to_owned();
                    s.models.insert(RunKind::Execute, model);
                },
                "not a model name",
            ),
            (|s| s.allowed_tools.push("--verbose".into()), "need a name"),
        ];
        for (change, expected) in broken {
            let mut s = ProjectSettings::default();
            change(&mut s);
            let reason = s.validate().unwrap_err();
            assert!(reason.contains(expected), "{reason}");
        }
    }

    #[test]
    fn usual_commands_can_be_set_and_blocked() {
        let mut s = ProjectSettings::default();
        // An empty text means that there is nothing to run.
        s.verify.build = Some(String::new());
        s.verify.test = Some("npm run a && npm run b | tee log\n".into());
        s.bash_denylist = ["curl * | sh", "npm run deploy:*"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(s.validate(), Ok(()));
    }

    #[test]
    fn thresholds_come_in_order() {
        let rules = |warn_pct, pause_pct, stop_pct| BudgetRules {
            warn_pct,
            pause_pct,
            stop_pct,
            step_down: true,
        };
        assert_eq!(BudgetRules::default(), rules(70, 90, 100));
        for good in [rules(70, 90, 100), rules(1, 1, 1), rules(100, 100, 100)] {
            assert_eq!(good.validate(), Ok(()));
        }
        for bad in [rules(0, 90, 100), rules(70, 90, 101)] {
            assert!(bad.validate().unwrap_err().contains("1 to 100"));
        }
        for bad in [rules(91, 90, 100), rules(70, 90, 89)] {
            assert!(bad.validate().unwrap_err().contains("Warn comes first"));
        }
    }

    #[test]
    fn full_autonomy_bypasses() {
        let s = ProjectSettings {
            full_autonomy: true,
            ..Default::default()
        };
        assert_eq!(
            s.execute_permission_mode(),
            PermissionMode::BypassPermissions
        );
    }

    #[test]
    fn pages_are_paths_on_the_dev_server() {
        let mut settings = ProjectSettings::default();
        assert_eq!(settings.pages(), ["/"]);
        let given = [
            "https://acme.example",
            "//acme.example",
            " /a?b=1 ",
            "/\\acme.example",
            "/\t/acme.example",
            "",
            "/b",
            "/c",
            "/d",
            "/e",
        ];
        settings.design_pages = given.map(str::to_owned).to_vec();
        assert_eq!(settings.pages(), ["/a?b=1", "/b", "/c", "/d"]);
    }
}
