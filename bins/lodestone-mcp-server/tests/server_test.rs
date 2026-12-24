//! The program as Claude Code starts it, with a real database.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use lodestone_domain::packet::Packet;
use lodestone_domain::{
    Answer, BudgetScope, DocumentKind, LinkDraft, LinkKind, RunExitStatus, RunKind, Task,
    TaskStatus,
};
use lodestone_guard::{Rules, Unsure};
use lodestone_store::{event_kinds, NewDocument, NewProject, NewRun, NewTask, Store};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

struct Setup {
    store: Store,
    task: Task,
    run_id: String,
    dir: tempfile::TempDir,
}

async fn set_up() -> Setup {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let store = Store::open(&dir.path().join("a.db")).await;
    let store = store.expect("the test can be set up");
    let workspace = store.create_workspace("Acme", "").await;
    let new = NewProject {
        workspace_id: workspace.expect("the test can be set up").id,
        name: "billing-api".into(),
        root_path: dir.path().join("work").to_string_lossy().into_owned(),
        stack_hint: String::new(),
        settings: Default::default(),
    };
    let project = store
        .create_project(&new)
        .await
        .expect("the test can be set up");
    let new = NewTask {
        project_id: project.id.clone(),
        title: "Add a rate".into(),
        scope_paths: vec!["src/**".into()],
        acceptance_criteria: vec!["The file names the rate".into()],
        ..Default::default()
    };
    let task = store
        .create_task(&new)
        .await
        .expect("the test can be set up");
    let new = NewRun {
        project_id: project.id,
        task_id: Some(task.id.clone()),
        kind: RunKind::Execute,
        model: "sonnet".into(),
        log_path: None,
        packet: Some(Packet {
            prompt: "Do the task below.".into(),
            parts: Vec::new(),
        }),
    };
    let run_id = store
        .create_run(&new)
        .await
        .expect("the test can be set up")
        .id;
    let rules = Rules {
        allowed: Vec::new(),
        closed: Vec::new(),
        folder: dir.path().to_owned(),
        own: "/work/billing-api".into(),
        scope: vec!["src/**".into()],
        denylist: vec!["docker push".into()],
        unsure: Unsure::Ask,
        advice: None,
        ..Rules::default()
    };
    let saved = rules.save(&dir.path().join("rules.json"));
    saved.expect("the test can be set up");
    Setup {
        store,
        task,
        run_id,
        dir,
    }
}

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: Lines<BufReader<ChildStdout>>,
}

impl Client {
    fn start(db: &Path, task_id: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_lodestone-mcp-server"))
            .arg(db)
            .arg(task_id)
            .arg(db.with_file_name("rules.json"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .expect("the program starts");
        let output = child.stdout.take().expect("it has an output");
        Self {
            input: child.stdin.take(),
            output: BufReader::new(output).lines(),
            child,
        }
    }

    async fn send(&mut self, line: &str) {
        let input = self.input.as_mut().expect("it still listens");
        let sent = input.write_all(format!("{line}\n").as_bytes()).await;
        sent.expect("it still listens");
    }

    async fn next(&mut self) -> Value {
        let line = self.output.next_line().await.expect("it answers");
        serde_json::from_str(&line.expect("it answers")).expect("it answers in JSON")
    }

    async fn ask(&mut self, method: &str, params: Value) -> Value {
        let message = json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params});
        self.send(&message.to_string()).await;
        let answer = self.next().await;
        assert_eq!(answer["id"], 7);
        answer
    }

    /// Calls a tool and gives its text, and whether it failed.
    async fn call(&mut self, name: &str, arguments: Value) -> (String, bool) {
        let params = json!({"name": name, "arguments": arguments});
        let result = self.ask("tools/call", params).await["result"].clone();
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        (text.to_owned(), result["isError"] == true)
    }
}

#[tokio::test]
async fn it_speaks_the_protocol() {
    let t = set_up().await;
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    // Claude Code asks this first, and goes on when it is not known.
    let unknown = client.ask("server/discover", json!({})).await;
    assert_eq!(unknown["error"]["code"], -32601);
    let hello = client
        .ask("initialize", json!({"protocolVersion": "2025-11-25"}))
        .await;
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    client
        .send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .await;
    let tools = client.ask("tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().unwrap().clone();
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(
        names,
        [
            "get_task",
            "get_context",
            "log_decision",
            "report_blocker",
            "check_budget",
            "add_note",
            "permission"
        ]
    );
    client.send("not json").await;
    assert_eq!(client.next().await["error"]["code"], -32700);
    assert!(client.call("format_disk", json!({})).await.1);
    // It ends with the session.
    client.input = None;
    assert!(client.child.wait().await.unwrap().success());
}

#[tokio::test]
async fn its_tools_read_and_write_the_database() {
    let t = set_up().await;
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);

    let (task, _) = client.call("get_task", json!({})).await;
    let task: Value = serde_json::from_str(&task).unwrap();
    assert_eq!(task["key"], t.task.key);
    assert_eq!(task["may_change"], json!(["src/**"]));

    let rate = json!({"title": "Rates are whole percent", "rationale": "No rounding."});
    assert!(!client.call("log_decision", rate).await.1);
    for n in 0..25 {
        let more = json!({"title": format!("More\u{202e} {n}"), "rationale": "So."});
        assert!(!client.call("log_decision", more).await.1);
    }
    let kept = t.store.list_task_decisions(&t.task.id).await.unwrap();
    assert_eq!(kept.len(), 20);
    assert_eq!(kept[1].title, "More 0");
    let note = json!({"text": "The key was AWS_SECRET_ACCESS_KEY=abcdefghijklmnop1234 there."});
    assert!(!client.call("add_note", note).await.1);
    let (context, _) = client.call("get_context", json!({})).await;
    assert!(context.contains("- Rates are whole percent: No rounding."));
    assert!(context.contains(&format!("- {}: The key was", t.task.key)));
    assert!(!context.contains("abcdefghijklmnop1234"), "{context}");
    assert!(!context.contains("Do the task below."));
    let (context, _) = client.call("get_context", json!({"start": true})).await;
    assert!(context.ends_with("Do the task below."));

    let (budget, _) = client.call("check_budget", json!({})).await;
    assert_eq!(budget, "No limit is set.");
    let limit = t.store.set_limit(BudgetScope::Daily, None, Some(1_000));
    limit.await.unwrap();
    let (budget, _) = client.call("check_budget", json!({})).await;
    assert_eq!(budget, "- daily: 0 of 1000 tokens, 0%");

    let what = json!({"what": "rates.txt is missing"});
    assert!(!client.call("report_blocker", what).await.1);
    let events = t.store.list_task_events(&t.task.id).await.unwrap();
    let blocker = events.last().unwrap();
    assert_eq!(blocker.kind, event_kinds::BLOCKER_REPORTED);
    assert_eq!(blocker.payload["run_id"], t.run_id.as_str());

    // What makes no sense is explained, and nothing is written.
    assert!(client.call("add_note", json!({})).await.1);
    let long = "x".repeat(3_000);
    assert!(client.call("add_note", json!({"text": long})).await.1);
    let done = RunExitStatus::Success;
    t.store.finish_run(&t.run_id, done, None).await.unwrap();
    assert!(client.call("add_note", json!({"text": "late"})).await.1);
}

#[tokio::test]
async fn a_session_tells_a_linked_project_what_changed() {
    let t = set_up().await;
    let own = t.store.get_project(&t.task.project_id).await.unwrap();
    let add = |name: &str| NewProject {
        workspace_id: own.workspace_id.clone(),
        name: name.into(),
        root_path: format!("/work/{name}"),
        stack_hint: String::new(),
        settings: Default::default(),
    };
    let web = t.store.create_project(&add("web-app")).await.unwrap();
    t.store.create_project(&add("mobile")).await.unwrap();
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    let to_web = |text: &str| json!({"project": "web-app", "text": text});
    // Without a link there is nobody to tell.
    let (refused, is_error) = client.call("tell_project", to_web("x")).await;
    assert!(
        is_error && refused.contains("no linked project"),
        "{refused}"
    );

    let link = LinkDraft {
        from_id: own.id.clone(),
        to_id: web.id.clone(),
        kind: LinkKind::Api,
        title: "Invoices REST v2".into(),
        note: String::new(),
        task_ids: Vec::new(),
    };
    t.store.create_link(link).await.unwrap();
    let tools = client.ask("tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().unwrap().clone();
    let tool = tools.last().unwrap();
    assert_eq!(tool["name"], "tell_project");
    let about = tool["description"].as_str().unwrap();
    let line = "- web-app (WEB) calls the API of this project: Invoices REST v2";
    assert!(about.contains(line) && !about.contains("mobile"), "{about}");

    let secret = "amount became amountMinor. AWS_SECRET_ACCESS_KEY=abcdefghijklmnop1234";
    let (kept, is_error) = client.call("tell_project", to_web(secret)).await;
    assert!(!is_error && kept.contains("web-app"), "{kept}");
    let sent = t.store.messages_for(&web.id).await.unwrap();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].text.starts_with("amount became amountMinor."));
    assert!(!sent[0].text.contains("abcdefghijklmnop1234"));
    // The letters of its task keys name a project too, and the newest words count.
    let by_key = json!({"project": "WEB", "text": "amount is gone."});
    assert!(!client.call("tell_project", by_key).await.1);
    let sent = t.store.messages_for(&web.id).await.unwrap();
    assert_eq!((sent.len(), sent[0].text.as_str()), (1, "amount is gone."));

    for wrong in [
        json!({"project": "mobile", "text": "x"}),
        json!({"project": "web-app"}),
        to_web(&"x".repeat(1_001)),
    ] {
        assert!(client.call("tell_project", wrong).await.1);
    }
    // An empty text takes it back, and that there is nothing any more is said too.
    let (gone, is_error) = client.call("tell_project", to_web(" ")).await;
    assert!(!is_error && gone.contains("Taken back"), "{gone}");
    assert!(t.store.messages_for(&web.id).await.unwrap().is_empty());
    let (gone, _) = client.call("tell_project", to_web("")).await;
    assert!(gone.contains("nothing to take back"), "{gone}");
    assert!(!client.call("tell_project", to_web("total is new.")).await.1);
    let (context, _) = client.call("get_context", json!({})).await;
    assert!(context.contains("- web-app:\n> total is new."), "{context}");

    // What the other project told is there to look up when a task was told it, and not before: this one runs already.
    let new = NewTask {
        project_id: web.id.clone(),
        title: "Show the total".into(),
        ..Default::default()
    };
    let theirs = t.store.create_task(&new).await.unwrap();
    let leave = t
        .store
        .leave_message(&theirs.id, &own.id, "We sort by total.");
    leave.await.unwrap();
    let (context, _) = client.call("get_context", json!({})).await;
    assert!(!context.contains("We sort by total."), "{context}");
    use TaskStatus::{Done, InProgress, Ready, Verifying};
    for to in [Ready, InProgress, Verifying, Done] {
        t.store.set_task_status(&theirs.id, to, None).await.unwrap();
    }
    let (context, _) = client.call("get_context", json!({})).await;
    assert!(!context.contains("We sort by total."), "{context}");
    let told = t.store.messages_for(&own.id).await.unwrap().remove(0).id;
    t.store.messages_told(&[told], &t.task.id).await.unwrap();
    let (context, _) = client.call("get_context", json!({})).await;
    assert!(
        context.contains("- web-app (WEB-1):\n> We sort by total."),
        "{context}"
    );
    // When the session is over, nobody stands by what it says.
    let done = RunExitStatus::Success;
    t.store.finish_run(&t.run_id, done, None).await.unwrap();
    assert!(client.call("tell_project", to_web("late")).await.1);
}

#[tokio::test]
async fn a_session_reads_what_research_found_out() {
    let t = set_up().await;
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    let path = ".lodestone/docs/research/ACM-1-rates.md";
    let read = |path: &str| json!({ "path": path });
    let (_, is_error) = client.call("read_research", read(path)).await;
    assert!(is_error, "there is none yet");
    for (kind, path) in [
        (DocumentKind::Research, path),
        (DocumentKind::Rules, ".lodestone/docs/RULES.md"),
    ] {
        let document = NewDocument {
            project_id: t.task.project_id.clone(),
            kind,
            path: path.into(),
        };
        for text in ["old", "Use Acme Rates."] {
            t.store
                .save_document_version(&document, text)
                .await
                .unwrap();
        }
    }
    let (_, is_error) = client.call("read_research", read(path)).await;
    assert!(is_error, "its file is not there");
    let file = t.dir.path().join("work").join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "Use Acme Rates.").unwrap();
    let tools = client.ask("tools/list", json!({})).await;
    let tools = tools["result"]["tools"].as_array().unwrap().clone();
    let about = tools.last().unwrap()["description"].as_str().unwrap();
    assert!(about.contains(path) && !about.contains("RULES"), "{about}");
    let (text, is_error) = client.call("read_research", read(path)).await;
    assert_eq!((text.as_str(), is_error), ("Use Acme Rates.", false));
    let document = NewDocument {
        project_id: t.task.project_id.clone(),
        kind: DocumentKind::Research,
        path: path.into(),
    };
    let theirs = "Use it with ACME_API_KEY=abcd1234efgh5678ijkl";
    let saved = t.store.save_document_version(&document, theirs).await;
    saved.unwrap();
    let (text, _) = client.call("read_research", read(path)).await;
    assert!(text.starts_with("Use it") && !text.contains("abcd1234"));
    let (why, is_error) = client
        .call("read_research", read(".lodestone/docs/RULES.md"))
        .await;
    assert!(is_error && why.contains(path), "{why}");
}

#[tokio::test]
async fn projects_with_one_name_are_told_apart() {
    let t = set_up().await;
    let own = t.store.get_project(&t.task.project_id).await.unwrap();
    for root in ["/work/a", "/work/b"] {
        let new = NewProject {
            workspace_id: own.workspace_id.clone(),
            name: "web-app".into(),
            root_path: root.into(),
            stack_hint: String::new(),
            settings: Default::default(),
        };
        let web = t.store.create_project(&new).await.unwrap();
        let link = LinkDraft {
            from_id: web.id,
            to_id: own.id.clone(),
            kind: LinkKind::Library,
            title: "@acme/ui".into(),
            note: String::new(),
            task_ids: Vec::new(),
        };
        t.store.create_link(link).await.unwrap();
    }
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    let by_name = json!({"project": "web-app", "text": "x"});
    let (why, is_error) = client.call("tell_project", by_name).await;
    assert!(
        is_error && why.contains("web-app (WEB), web-app (WEB2)"),
        "{why}"
    );
    let by_key = json!({"project": "WEB2", "text": "x"});
    assert!(!client.call("tell_project", by_key).await.1);
}

#[tokio::test]
async fn a_command_waits_for_the_user_and_nothing_else_does() {
    let t = set_up().await;
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    let ask = |id: u32, command: &str| {
        let input = json!({"command": command, "description": "x"});
        let given = json!({"tool_name": "Bash", "input": input, "tool_use_id": "u"});
        let params = json!({"name": "permission", "arguments": given});
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params}).to_string()
    };
    let decision = |answer: &Value| -> Value {
        let content = answer["result"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap()
    };
    let asked = || async {
        loop {
            if let Some(first) = t.store.open_permissions().await.unwrap().pop() {
                return first;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };

    client.send(&ask(1, "docker ps")).await;
    let first = asked().await;
    assert_eq!(
        (first.what.as_str(), first.tool.as_str()),
        ("docker ps", "Bash")
    );
    assert_eq!(first.task_id, t.task.id);
    // Another tool answers meanwhile.
    assert!(!client.call("get_task", json!({})).await.1);
    t.store
        .answer_permission(&first.id, Answer::Allowed)
        .await
        .unwrap();
    let answer = client.next().await;
    assert_eq!(answer["id"], 1);
    let given = json!({"command": "docker ps", "description": "x"});
    let allowed = json!({"behavior": "allow", "updatedInput": given});
    assert_eq!(decision(&answer), allowed);

    client.send(&ask(2, "docker ps")).await;
    let second = asked().await;
    t.store
        .answer_permission(&second.id, Answer::Denied)
        .await
        .unwrap();
    let denied = decision(&client.next().await);
    assert_eq!(denied["behavior"], "deny");
    assert!(denied["message"].as_str().unwrap().contains("said no"));

    // What is never allowed is not asked, and neither is what nobody could read.
    client.send(&ask(3, "docker push acme/billing")).await;
    assert_eq!(decision(&client.next().await)["behavior"], "deny");
    let long = format!("docker run x {}", "y".repeat(5_000));
    client.send(&ask(4, &long)).await;
    assert_eq!(decision(&client.next().await)["behavior"], "deny");
    assert!(t.store.open_permissions().await.unwrap().is_empty());
}

fn call(id: u32, tool: &str, input: Value) -> String {
    let given = json!({"tool_name": tool, "input": input, "tool_use_id": "u"});
    let params = json!({"name": "permission", "arguments": given});
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params}).to_string()
}

async fn asked(t: &Setup) -> lodestone_domain::Permission {
    loop {
        let open = t.store.open_permissions().await;
        if let Some(first) = open.expect("the questions can be read").pop() {
            return first;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_question_goes_when_nobody_waits_for_it() {
    let t = set_up().await;
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    let docker = || json!({"command": "docker ps"});
    client.send(&call(1, "Bash", docker())).await;
    let first = asked(&t).await;
    let cancelled = json!({"requestId": 1});
    let note = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": cancelled});
    client.send(&note.to_string()).await;
    let gone = async {
        while !t.store.open_permissions().await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let gone = tokio::time::timeout(Duration::from_secs(5), gone).await;
    gone.expect("the user does not see it any more");
    let late = t.store.answer_permission(&first.id, Answer::Allowed).await;
    assert!(late.is_err());

    // And when its run is over, it gets an answer.
    client.send(&call(2, "Bash", docker())).await;
    asked(&t).await;
    let stopped = RunExitStatus::Cancelled;
    t.store.finish_run(&t.run_id, stopped, None).await.unwrap();
    let answer = tokio::time::timeout(Duration::from_secs(5), client.next()).await;
    assert!(answer
        .expect("it does not wait on")
        .to_string()
        .contains("deny"));
}

#[tokio::test]
async fn the_user_sees_what_is_written_and_each_no_names_its_command() {
    let t = set_up().await;
    let mut client = Client::start(&t.dir.path().join("a.db"), &t.task.id);
    let write = json!({"file_path": ".claude/settings.json", "content": "{\"hooks\": 1}"});
    let docker = json!({"command": "docker ps; rm -rf ."});
    for (id, tool, input, shown) in [
        (1, "Write", write, "{\"hooks\": 1}"),
        // Where it runs is not known here. The hook knew it.
        (2, "Bash", docker, "docker ps; rm -rf ."),
    ] {
        client.send(&call(id, tool, input)).await;
        let question = asked(&t).await;
        assert!(question.what.contains(shown), "{}", question.what);
        let no = t.store.answer_permission(&question.id, Answer::Denied);
        no.await.unwrap();
        let answer = client.next().await.to_string();
        let name = question.what.lines().next().unwrap();
        assert!(answer.contains(&format!("said no to `{name}")), "{answer}");
    }
}

#[tokio::test]
async fn without_its_database_it_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut client = Client::start(&dir.path().join("none.db"), "x");
    assert!(!client.child.wait().await.unwrap().success());
    assert!(!dir.path().join("none.db").exists());
}
