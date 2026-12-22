//! Asks the user whether a session may do something, and waits for the answer.

use std::fmt::Write;
use std::time::Duration;

use lodestone_context::secrets::mask;
use lodestone_domain::Answer;
use lodestone_guard::{judge, Verdict};
use lodestone_store::{NewPermission, StoreError};
use serde_json::{json, Value};

use crate::tools::Tools;

/// How long the user has to answer. A session that waits uses no tokens, but its task holds up others.
pub(crate) const ANSWER_LIMIT: Duration = Duration::from_secs(20 * 60);

/// How long one call of a tool may take. Claude Code gives up on a silent server after 30 minutes.
pub(crate) const CALL_LIMIT: Duration = Duration::from_secs(25 * 60);

/// How often is looked for the answer.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// Most characters of what is shown to the user. They must see all of what they allow.
const MAX_SHOWN: usize = 4_000;

impl Tools {
    /// Answers in the form that Claude Code expects. When something goes wrong, the answer is no.
    pub(crate) async fn permission(&self, given: &Value) -> Value {
        match self.ask(given).await {
            Ok(Ok(())) => json!({ "behavior": "allow", "updatedInput": given["input"] }),
            Ok(Err(why)) => json!({ "behavior": "deny", "message": why }),
            Err(e) => {
                let why = format!("The user could not be asked: {e} Do without it.");
                json!({ "behavior": "deny", "message": why })
            }
        }
    }

    async fn ask(&self, given: &Value) -> Result<Result<(), String>, StoreError> {
        let tool = given["tool_name"].as_str().unwrap_or_default();
        let input = &given["input"];
        let text = |key: &str| input[key].as_str();
        let what = text("command").or_else(|| text("file_path"));
        let what = what.map_or_else(|| input.to_string(), str::to_owned);
        let shown = plain(&mask(&what));
        if shown.chars().count() > MAX_SHOWN {
            let why = "This is too long for the user to judge. Take smaller steps.";
            return Ok(Err(why.into()));
        }
        let why = match text("command").map(|c| judge(c, &self.rules.folder, &self.rules)) {
            Some(Verdict::Refused(why)) => return Ok(Err(why)),
            Some(Verdict::Unsure(why)) => why,
            _ => "Claude Code asks before it does this.".to_owned(),
        };
        let new = NewPermission {
            run_id: self.run().await?.id,
            tool: tool.to_owned(),
            what: shown,
            why,
            wait_ms: i64::try_from(self.wait.as_millis()).unwrap_or(i64::MAX),
        };
        let id = self.store.ask_permission(&new).await?;
        let answer = tokio::time::timeout(self.wait, self.answer_to(&id)).await;
        let answer = match answer {
            Ok(answer) => answer?,
            Err(_) => match self.store.answer_permission(&id, Answer::Expired).await {
                Ok(()) => Answer::Expired,
                // The user was a moment faster.
                Err(StoreError::Invalid(_)) => self.answer_to(&id).await?,
                Err(e) => return Err(e),
            },
        };
        Ok(match answer {
            Answer::Allowed => Ok(()),
            Answer::Denied => {
                Err("The user said no. Do without it, or call report_blocker.".into())
            }
            Answer::Expired => {
                Err("The user did not answer. Do without it, or call report_blocker.".into())
            }
        })
    }

    async fn answer_to(&self, id: &str) -> Result<Answer, StoreError> {
        loop {
            if let Some(answer) = self.store.permission_answer(id).await? {
                return Ok(answer);
            }
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    }
}

/// The text with every character visible that would hide or turn around a part of it.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        let hides = matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
        if hides || (c.is_control() && !matches!(c, '\n' | '\t')) {
            let _ = write!(plain, "\\u{{{:x}}}", u32::from(c));
        } else {
            plain.push(c);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use lodestone_domain::RunKind;
    use lodestone_guard::{Rules, Unsure};
    use lodestone_store::{NewProject, NewRun, NewTask, Store};
    use serde_json::json;

    use super::plain;
    use crate::tools::Tools;

    #[tokio::test]
    async fn without_an_answer_it_is_a_no() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("a.db")).await.unwrap();
        let workspace = store.create_workspace("Acme", "").await.unwrap();
        let new = NewProject {
            workspace_id: workspace.id,
            name: "billing-api".into(),
            root_path: "/work/billing-api".into(),
            stack_hint: String::new(),
            settings: Default::default(),
        };
        let project = store.create_project(&new).await.unwrap();
        let new = NewTask {
            project_id: project.id.clone(),
            title: "Add a rate".into(),
            ..Default::default()
        };
        let task = store.create_task(&new).await.unwrap();
        let new = NewRun {
            project_id: project.id,
            task_id: Some(task.id.clone()),
            kind: RunKind::Execute,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        store.create_run(&new).await.unwrap();
        let rules = Rules {
            folder: dir.path().to_owned(),
            own: "/work/billing-api".into(),
            scope: Vec::new(),
            denylist: Vec::new(),
            unsure: Unsure::Ask,
            advice: None,
        };
        let mut tools = Tools::new(store.clone(), &task.id, rules);
        tools.wait = Duration::from_millis(30);
        let given = json!({"tool_name": "Bash", "input": {"command": "docker ps"}});
        let answer = tools.permission(&given).await;
        assert_eq!(answer["behavior"], "deny");
        let why = answer["message"].as_str().unwrap();
        assert!(why.contains("did not answer"), "{why}");
        let events = store.list_task_events(&task.id).await.unwrap();
        assert_eq!(events.last().unwrap().payload["answer"], "expired");
    }

    #[test]
    fn nothing_of_a_command_is_hidden() {
        assert_eq!(plain("a\tb\nc é"), "a\tb\nc é");
        assert_eq!(
            plain("rm x\r\u{202e}y\u{200b}"),
            "rm x\\u{d}\\u{202e}y\\u{200b}"
        );
    }
}
