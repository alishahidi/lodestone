//! What to run: [`RunSpec`] and the `claude` argument list built from it.

use std::ffi::OsString;
use std::path::PathBuf;

use lodestone_domain::PermissionMode;

/// Default number of identical tool errors that ends a run.
pub const DEFAULT_LOOP_THRESHOLD: u32 = 3;

/// The tools of a session that changes nothing and starts no program. Plan mode does not promise
/// that: it allows some commands, and writes a file to `~/.claude/plans`.
const READ_TOOLS: [&str; 3] = ["Read", "Glob", "Grep"];

/// A picture or a PDF that the session gets together with its prompt, so that it needs no tool to see it.
#[derive(Clone, PartialEq, Eq)]
pub struct Attachment {
    /// The name that stands above it in the prompt.
    pub name: String,
    /// Its type, such as `image/png` or `application/pdf`.
    pub media_type: String,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            name,
            media_type,
            bytes,
        } = self;
        write!(f, "{name:?} ({media_type}, {} bytes)", bytes.len())
    }
}

/// Texts that must not get into a log. Not even their number is told when this is printed.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Hidden(pub Vec<String>);

impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hidden")
    }
}

impl Hidden {
    /// The text without them, also where they are written as in JSON.
    pub fn take_out(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for value in self.0.iter().filter(|v| !v.is_empty()) {
            let json = serde_json::Value::from(value.as_str()).to_string();
            text = text.replace(json.trim_matches('"'), HIDDEN);
            text = text.replace(value.as_str(), HIDDEN);
        }
        text
    }
}

/// What stands where something was hidden.
const HIDDEN: &str = "[hidden]";

/// Everything needed to start one headless Claude Code session.
///
/// The prompt is written to the process's stdin (not argv), so long context
/// packets never hit command-line length limits.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSpec {
    /// Working directory (the project root or a worktree).
    pub cwd: PathBuf,
    /// `--add-dir`: more folders that its tools reach.
    pub more_folders: Vec<PathBuf>,
    /// The user prompt.
    pub prompt: String,
    /// What comes with it.
    pub attachments: Vec<Attachment>,
    /// `--model`.
    pub model: Option<String>,
    /// `--max-turns`.
    pub max_turns: Option<u32>,
    /// `--append-system-prompt`.
    pub append_system_prompt: Option<String>,
    /// A file whose text is added to the system prompt, for what is too long for an argument.
    pub append_system_prompt_file: Option<PathBuf>,
    /// `--tools`: the only built-in tools there are in the session. Empty means all of them.
    pub tools: Vec<String>,
    /// `--allowedTools`.
    pub allowed_tools: Vec<String>,
    /// `--disallowedTools`.
    pub disallowed_tools: Vec<String>,
    /// `--permission-mode`.
    pub permission_mode: Option<PermissionMode>,
    /// `--mcp-config` file.
    pub mcp_config: Option<PathBuf>,
    /// `--plugin-dir`: a folder with skills for this session alone.
    pub plugin: Option<PathBuf>,
    /// `--strict-mcp-config`: ignore MCP servers configured elsewhere.
    pub strict_mcp_config: bool,
    /// `--setting-sources` (empty means Claude Code's default).
    pub setting_sources: Vec<String>,
    /// `--settings`: settings for this session alone, as JSON.
    pub settings: Option<String>,
    /// `--permission-prompt-tool`: the MCP tool that is asked about what is not allowed already.
    /// Without one, that is refused.
    pub permission_tool: Option<String>,
    /// `--json-schema` for structured output.
    pub json_schema: Option<String>,
    /// Keep the session on disk (off: `--no-session-persistence`).
    pub persist_session: bool,
    /// Take messages while it works (`--input-format stream-json`): see
    /// [`Steering`](crate::Steering).
    pub steerable: bool,
    /// `--resume`: go on with this session. `prompt` is what it is told then.
    pub resume: Option<String>,
    /// `--resume-session-at`: goes on after this line of that session, as if nothing came later. The
    /// name of a line is its `uuid`. Claude Code does not list this option in its help.
    pub resume_at: Option<String>,
    /// `--fork-session`: goes on with a copy of that session, which has a name of its own.
    pub fork: bool,
    /// What that session has cost so far, in dollars. Claude Code counts it again.
    pub cost_before: f64,
    /// Extra environment variables for the process.
    pub env: Vec<(String, String)>,
    /// What is taken out of everything the session writes, before anybody reads it.
    pub hidden: Hidden,
    /// File that receives the raw stream (one JSON object per line).
    pub log_path: Option<PathBuf>,
    /// Identical tool errors that end the run; `None` disables the check.
    pub loop_threshold: Option<u32>,
}

impl RunSpec {
    /// A spec with the given directory and prompt and safe defaults:
    /// only the tools that read, loop detection on, no session persistence.
    pub fn new(cwd: impl Into<PathBuf>, prompt: impl Into<String>) -> Self {
        Self {
            cwd: cwd.into(),
            more_folders: Vec::new(),
            prompt: prompt.into(),
            attachments: Vec::new(),
            model: None,
            max_turns: None,
            append_system_prompt: None,
            append_system_prompt_file: None,
            tools: READ_TOOLS.map(Into::into).into(),
            allowed_tools: Vec::new(),
            disallowed_tools: Vec::new(),
            permission_mode: Some(PermissionMode::DontAsk),
            mcp_config: None,
            plugin: None,
            strict_mcp_config: true,
            setting_sources: vec!["project".into(), "local".into()],
            settings: None,
            permission_tool: None,
            json_schema: None,
            persist_session: false,
            steerable: false,
            resume: None,
            resume_at: None,
            fork: false,
            cost_before: 0.0,
            env: Vec::new(),
            hidden: Hidden::default(),
            log_path: None,
            loop_threshold: Some(DEFAULT_LOOP_THRESHOLD),
        }
    }

    fn has_subagents(&self) -> bool {
        // The tool is called "Agent". "Task" is its older name.
        let starts_them = |tool: &String| matches!(tool.as_str(), "Agent" | "Task");
        self.tools.is_empty() || self.tools.iter().any(starts_them)
    }

    /// The arguments for a session that the user has in a terminal: the same rules and tools, but it asks them, and it
    /// may do what their own settings allow. A new session gets the name `session`.
    pub fn to_terminal_args(&self, session: &str) -> Vec<OsString> {
        let mut a: Vec<OsString> = Vec::new();
        let mut add = |name: &str, value: OsString| {
            if !value.is_empty() {
                a.extend([name.into(), value]);
            }
        };
        add("--model", self.model.clone().unwrap_or_default().into());
        let words = self.append_system_prompt.clone().unwrap_or_default();
        add("--append-system-prompt", words.into());
        let more = self.append_system_prompt_file.clone().unwrap_or_default();
        add("--append-system-prompt-file", more.into());
        for folder in &self.more_folders {
            add("--add-dir", folder.into());
        }
        add("--allowedTools", self.allowed_tools.join(",").into());
        add("--disallowedTools", self.disallowed_tools.join(",").into());
        add(
            "--mcp-config",
            self.mcp_config.clone().unwrap_or_default().into(),
        );
        add(
            "--plugin-dir",
            self.plugin.clone().unwrap_or_default().into(),
        );
        add("--setting-sources", self.setting_sources.join(",").into());
        add(
            "--settings",
            self.settings.clone().unwrap_or_default().into(),
        );
        match &self.resume {
            Some(before) => add("--resume", before.into()),
            None => add("--session-id", session.into()),
        }
        if self.strict_mcp_config {
            a.push("--strict-mcp-config".into());
        }
        a
    }

    /// The `claude` arguments for this spec (without the program name).
    pub fn to_args(&self) -> Vec<OsString> {
        let mut a: Vec<OsString> = vec![
            "-p".into(),
            "--output-format".into(),
            "stream-json".into(),
            // Required by Claude Code for stream-json in print mode.
            "--verbose".into(),
        ];
        match &self.permission_tool {
            Some(tool) => a.extend(["--permission-prompt-tool".into(), tool.into()]),
            // Headless: anything that would prompt is denied, never hangs.
            None => a.extend(["--permission-prompts".into(), "none".into()]),
        }
        for folder in &self.more_folders {
            a.push("--add-dir".into());
            a.push(folder.into());
        }
        if let Some(m) = &self.model {
            a.push("--model".into());
            a.push(m.into());
        }
        if let Some(n) = self.max_turns {
            a.push("--max-turns".into());
            a.push(n.to_string().into());
        }
        if let Some(s) = &self.append_system_prompt {
            a.push("--append-system-prompt".into());
            a.push(s.into());
        }
        if let Some(file) = &self.append_system_prompt_file {
            a.push("--append-system-prompt-file".into());
            a.push(file.into());
        }
        if !self.tools.is_empty() {
            a.push("--tools".into());
            a.push(self.tools.join(",").into());
        }
        if !self.allowed_tools.is_empty() {
            a.push("--allowedTools".into());
            a.push(self.allowed_tools.join(",").into());
        }
        if !self.disallowed_tools.is_empty() {
            a.push("--disallowedTools".into());
            a.push(self.disallowed_tools.join(",").into());
        }
        if let Some(mode) = self.permission_mode {
            a.push("--permission-mode".into());
            a.push(mode.as_str().into());
        }
        if let Some(p) = &self.mcp_config {
            a.push("--mcp-config".into());
            a.push(p.into());
        }
        if let Some(p) = &self.plugin {
            a.push("--plugin-dir".into());
            a.push(p.into());
        }
        if self.strict_mcp_config {
            a.push("--strict-mcp-config".into());
        }
        if !self.setting_sources.is_empty() {
            a.push("--setting-sources".into());
            a.push(self.setting_sources.join(",").into());
        }
        if let Some(s) = &self.settings {
            a.push("--settings".into());
            a.push(s.into());
        }
        if let Some(s) = &self.json_schema {
            a.push("--json-schema".into());
            a.push(s.into());
        }
        if self.has_subagents() {
            // Otherwise their words are missing in the stream. The session's own model never sees
            // the stream, so it costs nothing.
            a.push("--forward-subagent-text".into());
        }
        if self.steerable {
            a.extend(["--input-format", "stream-json", "--replay-user-messages"].map(Into::into));
        } else if !self.attachments.is_empty() {
            // The prompt is a line of JSON then, and not only a text.
            a.extend(["--input-format", "stream-json"].map(Into::into));
        }
        if let Some(session) = &self.resume {
            a.push("--resume".into());
            a.push(session.into());
            if let Some(line) = &self.resume_at {
                a.push("--resume-session-at".into());
                a.push(line.into());
            }
            if self.fork {
                a.push("--fork-session".into());
            }
        }
        if !self.persist_session {
            a.push("--no-session-persistence".into());
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_in_a_terminal_is_guarded_and_asks_the_user() {
        let mut spec = RunSpec::new("/data/T", "");
        spec.settings = Some("{}".into());
        let args = strs(&spec.to_terminal_args("s1"));
        assert!(args.windows(2).any(|w| w == ["--settings", "{}"]));
        assert!(args.windows(2).any(|w| w == ["--session-id", "s1"]));
        for never in ["-p", "--permission-prompts", "--permission-mode", "--tools"] {
            assert!(!args.iter().any(|a| a == never), "{never}");
        }
        spec.resume = Some("s0".into());
        let args = strs(&spec.to_terminal_args("s0"));
        assert!(args.windows(2).any(|w| w == ["--resume", "s0"]));
        assert!(!args.iter().any(|a| a == "--session-id"));
    }

    fn strs(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn defaults_are_headless_and_read_only() {
        let args = strs(&RunSpec::new("/p", "hi").to_args());
        assert_eq!(
            &args[..4],
            ["-p", "--output-format", "stream-json", "--verbose"]
        );
        assert!(args
            .windows(2)
            .any(|w| w == ["--permission-mode", "dontAsk"]));
        assert!(args.windows(2).any(|w| w == ["--tools", "Read,Glob,Grep"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--permission-prompts", "none"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--setting-sources", "project,local"]));
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        assert!(args.contains(&"--no-session-persistence".to_owned()));
        // The prompt travels on stdin, never argv.
        assert!(!args.contains(&"hi".to_owned()));
    }

    #[test]
    fn a_session_goes_on_from_one_of_its_lines_as_a_copy() {
        let mut s = RunSpec::new("/p", "x");
        s.resume_at = Some("line".into());
        s.fork = true;
        let of_session = |args: &[String]| {
            let from = args.iter().position(|a| a == "--resume")?;
            Some(args[from..from + 5].to_vec())
        };
        let args = strs(&s.to_args());
        assert_eq!(of_session(&args), None);
        // Without a session there is nothing to copy.
        assert!(!args.iter().any(|a| a == "--fork-session" || a == "line"));
        s.resume = Some("6f1c".into());
        let expected = [
            "--resume",
            "6f1c",
            "--resume-session-at",
            "line",
            "--fork-session",
        ];
        assert_eq!(of_session(&strs(&s.to_args())).unwrap(), expected);
    }

    #[test]
    fn a_prompt_with_a_picture_goes_in_as_json() {
        let mut spec = RunSpec::new("/p", "x");
        let as_json = |spec: &RunSpec| {
            let args = strs(&spec.to_args());
            args.windows(2)
                .any(|w| w == ["--input-format", "stream-json"])
        };
        assert!(!as_json(&spec));
        spec.attachments.push(Attachment {
            name: "a.png".into(),
            media_type: "image/png".into(),
            bytes: vec![1, 2, 3],
        });
        assert!(as_json(&spec));
        assert!(!strs(&spec.to_args()).contains(&"--replay-user-messages".to_owned()));
        // The bytes do not end up in a log.
        assert!(format!("{spec:?}").contains("3 bytes"));
    }

    #[test]
    fn the_words_of_subagents_are_wanted_when_there_can_be_some() {
        let wants = |tools: &[&str]| {
            let mut spec = RunSpec::new("/p", "x");
            spec.tools = tools.iter().map(|t| (*t).to_owned()).collect();
            strs(&spec.to_args()).contains(&"--forward-subagent-text".to_owned())
        };
        assert!(wants(&[]) && wants(&["Read", "Agent"]) && wants(&["Task"]));
        assert!(!wants(&["Read", "Bash"]));
    }

    #[test]
    fn all_options_render() {
        let mut s = RunSpec::new("/p", "x");
        s.more_folders = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        s.model = Some("sonnet".into());
        s.max_turns = Some(30);
        s.append_system_prompt = Some("rules".into());
        s.allowed_tools = vec!["Read".into(), "Edit".into()];
        s.disallowed_tools = vec!["WebFetch".into()];
        s.permission_mode = Some(PermissionMode::AcceptEdits);
        s.mcp_config = Some(PathBuf::from("/p/.lodestone/runs/r.mcp.json"));
        s.plugin = Some(PathBuf::from("/p/kit"));
        s.settings = Some("{\"a\":1}".into());
        s.permission_tool = Some("mcp__a__b".into());
        s.json_schema = Some("{}".into());
        s.persist_session = true;
        s.steerable = true;
        s.resume = Some("6f1c".into());
        let args = strs(&s.to_args());
        for pair in [
            ["--add-dir", "/a"],
            ["--add-dir", "/b"],
            ["--model", "sonnet"],
            ["--max-turns", "30"],
            ["--append-system-prompt", "rules"],
            ["--allowedTools", "Read,Edit"],
            ["--disallowedTools", "WebFetch"],
            ["--permission-mode", "acceptEdits"],
            ["--mcp-config", "/p/.lodestone/runs/r.mcp.json"],
            ["--plugin-dir", "/p/kit"],
            ["--settings", "{\"a\":1}"],
            ["--permission-prompt-tool", "mcp__a__b"],
            ["--json-schema", "{}"],
            ["--input-format", "stream-json"],
            ["--resume", "6f1c"],
        ] {
            assert!(args.windows(2).any(|w| w == pair), "missing {pair:?}");
        }
        assert!(!args.contains(&"--no-session-persistence".to_owned()));
        // With "none" the tool would never be asked.
        assert!(!args.contains(&"--permission-prompts".to_owned()));
    }
}
