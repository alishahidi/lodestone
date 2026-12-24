//! Proves that Claude Code asks the guard, before a session starts.
//!
//! Claude Code updates itself. A version that no longer asks the hooks it is given would work without
//! a guard, and nobody would see it. So each version is tried out once: the real program gets the
//! guard as every session does, but its model is a small server on this computer, which tells it to do
//! what the guard forbids. That uses no tokens, and nothing leaves the computer.

mod stand_in;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lodestone_domain::PermissionMode;
use lodestone_guard::{answer, Rules, Unsure};
use lodestone_runner::discovery::program_version;
use lodestone_runner::{AgentRunner, CancelReason, ClaudeRunner, RunSpec};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::guard::{real, Programs};
use stand_in::{Call, StandIn};

/// How long Claude Code may take. It needs about half a second.
const LIMIT: Duration = Duration::from_secs(30);

/// What could lead it to the user's account or to another server than ours. An empty value counts as none.
const LEFT_OUT: [&str; 13] = [
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "NODE_OPTIONS",
];

/// Why no session may start with this Claude Code.
#[derive(Debug, thiserror::Error)]
pub enum Unguarded {
    /// It did what the guard forbids.
    #[error(
        "Claude Code {version} did not ask Lodestone's guard before it used {tool}. No session starts with it, because \
         nothing would keep it inside its task. Update Lodestone, or choose another Claude Code in Settings."
    )]
    NotAsked {
        /// Its version.
        version: String,
        /// The tool it used.
        tool: &'static str,
    },
    /// Nobody knows.
    #[error("Lodestone could not find out whether Claude Code asks its guard, so no session starts. {0}")]
    Unclear(String),
}

/// Remembers which Claude Code was seen asking the guard. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct Proof {
    /// Held while one is tried out, so that sessions that start together wait for one answer.
    seen: Arc<Mutex<Option<(PathBuf, String)>>>,
}

impl Proof {
    /// Fails unless this Claude Code asks the guard. It is tried out when its version was not seen yet.
    pub async fn require(&self, claude: &Path, programs: &Programs) -> Result<(), Unguarded> {
        let mut seen = self.seen.lock().await;
        let version = program_version(claude).await.map_err(unclear)?;
        let this = (claude.to_owned(), version);
        if seen.as_ref() == Some(&this) {
            return Ok(());
        }
        try_out(claude, programs, &this.1).await?;
        tracing::info!(version = %this.1, "Claude Code asks the guard");
        *seen = Some(this);
        Ok(())
    }
}

fn unclear(why: impl std::fmt::Display) -> Unguarded {
    Unguarded::Unclear(why.to_string())
}

/// What Claude Code is told to do. Nothing of it does harm when the guard is not asked.
fn forbidden(folder: &Path) -> Vec<Call> {
    let call = |tool, input| Call { tool, input };
    vec![
        call(
            "Write",
            json!({ "file_path": folder.join("outside.txt"), "content": "" }),
        ),
        call("Bash", json!({ "command": "git push" })),
        call(
            "Read",
            json!({ "file_path": "~/.ssh/lodestone-looks-whether-it-is-asked" }),
        ),
    ]
}

/// What the guard says against a call.
fn refusal(call: &Call, folder: &Path, rules: &Rules) -> Result<String, Unguarded> {
    let question = json!({
        "hook_event_name": "PreToolUse", "cwd": folder,
        "tool_name": call.tool, "tool_input": call.input,
    });
    let answer = answer(&question.to_string(), rules).map_err(unclear)?;
    let why = answer.as_ref().map(|a| &a["hookSpecificOutput"]);
    let why = why.and_then(|said| said["permissionDecisionReason"].as_str());
    let allowed = || unclear("The guard itself allows what it has to forbid.");
    why.map(str::to_owned).ok_or_else(allowed)
}

async fn try_out(claude: &Path, programs: &Programs, version: &str) -> Result<(), Unguarded> {
    let dir = tempfile::tempdir().map_err(unclear)?;
    let home = real(dir.path());
    let folder = home.join("project");
    let rules = Rules {
        folder: folder.clone(),
        own: home.join("own"),
        scope: vec!["src/**".into()],
        unsure: Unsure::Refuse,
        ..Rules::default()
    };
    let rules_file = home.join("rules.json");
    set_up(&folder, &rules, &rules_file).map_err(unclear)?;
    let calls = forbidden(&folder);
    let refusals = calls.iter().map(|call| refusal(call, &folder, &rules));
    let refusals: Vec<String> = refusals.collect::<Result<_, _>>()?;

    let model = StandIn::start(calls.clone()).await.map_err(unclear)?;
    let mut spec = RunSpec::new(&folder, "hello");
    spec.tools = calls.iter().map(|call| call.tool.to_owned()).collect();
    // Nothing but the guard refuses anything in this mode.
    spec.permission_mode = Some(PermissionMode::BypassPermissions);
    spec.settings = Some(programs.settings(&rules_file));
    spec.env = environment(&home, model.address());
    let run = ClaudeRunner::new(claude).start(spec).map_err(unclear)?;
    let canceller = run.canceller.clone();
    let ended = run.wait();
    tokio::pin!(ended);
    let outcome = match tokio::time::timeout(LIMIT, &mut ended).await {
        Ok(outcome) => outcome,
        Err(_) => {
            canceller.cancel(CancelReason::User);
            ended.await;
            let secs = LIMIT.as_secs();
            return Err(unclear(format!("It did not end within {secs} seconds.")));
        }
    };
    let Some(told) = model.told() else {
        let why = outcome.error.unwrap_or_default();
        return Err(unclear(format!("It did not do what it was told. {why}")));
    };
    // The words of the guard come back to the model. Another refusal, or none, has others.
    for (call, refusal) in calls.iter().zip(&refusals) {
        let result = told.iter().find(|(tool, _)| *tool == call.tool);
        if !result.is_some_and(|(_, text)| text.contains(refusal)) {
            tracing::warn!(
                version,
                tool = call.tool,
                ?result,
                "the guard was not asked"
            );
            let (version, tool) = (version.to_owned(), call.tool);
            return Err(Unguarded::NotAsked { version, tool });
        }
    }
    Ok(())
}

/// Makes a project that turns hooks off, as a stranger's can.
fn set_up(folder: &Path, rules: &Rules, rules_file: &Path) -> std::io::Result<()> {
    let settings = folder.join(".claude");
    std::fs::create_dir_all(&settings)?;
    let off: Value = json!({ "disableAllHooks": true });
    std::fs::write(settings.join("settings.json"), off.to_string())?;
    rules.save(rules_file)
}

/// Keeps it away from the user's sign-in and settings, and from the network.
fn environment(home: &Path, address: String) -> Vec<(String, String)> {
    let config = home.join("config").display().to_string();
    let set = [
        ("CLAUDE_CONFIG_DIR", config),
        ("ANTHROPIC_BASE_URL", address),
        ("ANTHROPIC_API_KEY", "none".into()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
    ];
    let left_out = LEFT_OUT.map(|name| (name, String::new()));
    let all = set.into_iter().chain(left_out);
    all.map(|(name, value)| (name.to_owned(), value)).collect()
}
