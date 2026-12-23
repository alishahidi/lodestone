//! Whether the real Claude Code reads the files that a library becomes.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use common::{item, library};
use lodestone_domain::library::default_order;
use lodestone_domain::ItemBody;
use lodestone_library::{project_files, Content};
use serde_json::{json, Value};

fn write(folder: &Path, path: &str, text: &str) {
    let file = folder.join(path);
    let above = file.parent().expect("the file has a folder");
    fs::create_dir_all(above).expect("the test can be set up");
    fs::write(file, text).expect("the test can be set up");
}

/// Each line of a file that is JSON.
fn lines(text: &str) -> Vec<Value> {
    let lines = text.lines().filter_map(|l| serde_json::from_str(l).ok());
    lines.collect()
}

#[test]
#[ignore = "real claude, spends tokens"]
fn real_claude_reads_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("billing-api");
    let mut items = library();
    let hook = ItemBody::Hook {
        event: "Stop".into(),
        matcher: String::new(),
        command: "touch hook-ran".into(),
        timeout_secs: Some(10),
        status_message: "Testing".into(),
        known_failures: String::new(),
        files: vec![],
    };
    // `make test` has nothing to test here.
    items.retain(|i| i.name != "Test changed modules");
    items.push(item("Leave a mark", hook));
    for file in project_files(&items, &default_order(), "api").files {
        let text = match file.content {
            Content::Whole(text) | Content::Part(text) => text,
            Content::Values(values) => values.to_string(),
        };
        write(&project, &file.path, &text);
    }
    write(
        &project,
        "src/db/invoices.sql",
        "create table invoices (id);\n",
    );

    let loaded = dir.path().join("loaded.jsonl");
    let listen = format!("(cat; echo) >> '{}'", loaded.display());
    let settings = json!({ "hooks": { "InstructionsLoaded": [
        { "hooks": [{ "type": "command", "command": listen }] }
    ] } });
    let output = Command::new("claude")
        .args(["-p", "--output-format", "stream-json", "--verbose"])
        .args(["--model", "haiku", "--no-session-persistence"])
        .args(["--setting-sources", "project,local"])
        .args([
            "--permission-mode",
            "dontAsk",
            "--tools",
            "Read,Agent,Skill",
        ])
        .args(["--settings", &settings.to_string()])
        .arg("Read the file src/db/invoices.sql. Then answer only: ok")
        .current_dir(&project)
        .stdin(Stdio::null())
        .output()
        .expect("claude runs");
    let stream = lines(&String::from_utf8_lossy(&output.stdout));
    let init = stream.iter().find(|l| l["subtype"] == "init").unwrap();
    println!(
        "agents: {}\nskills: {}\nservers: {}",
        init["agents"], init["skills"], init["mcp_servers"]
    );
    let result = stream.iter().find(|l| l["type"] == "result").unwrap();
    println!("cost: ${}", result["total_cost_usd"]);
    let has = |list: &str, name: &str| {
        let all = init[list].as_array().unwrap();
        all.iter().any(|v| v == name || v["name"] == name)
    };
    assert!(has("agents", "migration-reviewer"));
    assert!(has("skills", "release-notes"));
    assert!(has("slash_commands", "check-module"));
    assert!(has("mcp_servers", "tickets"));
    assert!(project.join("hook-ran").exists());

    let loaded = lines(&fs::read_to_string(loaded).unwrap());
    let why = |path: &str| {
        let ends = |l: &&Value| l["file_path"].as_str().is_some_and(|p| p.ends_with(path));
        let found = loaded.iter().find(ends);
        found.map(|l| l["load_reason"].as_str().unwrap_or_default().to_owned())
    };
    for (path, reason) in [
        ("billing-api/CLAUDE.md", "session_start"),
        ("billing-api/AGENTS.md", "include"),
        ("rules/lodestone-order.md", "session_start"),
        ("rules/lodestone-lookup.md", "session_start"),
        ("rules/money-and-rounding.md", "session_start"),
        ("rules/persistence.md", "path_glob_match"),
    ] {
        assert_eq!(why(path).as_deref(), Some(reason), "{path}");
        println!("{path}: {reason}");
    }
}
