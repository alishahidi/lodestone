//! A library with an item of every kind, for an invented project.

#![allow(dead_code)]

pub mod project;

use std::collections::BTreeMap;

use lodestone_domain::{InstructionFile, ItemBody, LibraryItem, McpServer};
use lodestone_library::{Content, LibraryFile, ProjectFiles};

/// An item of the workspace. Its id is its name.
pub fn item(name: &str, body: ItemBody) -> LibraryItem {
    LibraryItem {
        id: name.into(),
        workspace_id: "acme".into(),
        project_id: None,
        overrides_id: None,
        source_id: None,
        name: name.into(),
        enabled: true,
        used_by: None,
        body: body.checked().expect("the test can be set up"),
        version: 1,
        created_at: 0,
        updated_at: 0,
    }
}

pub fn rule(name: &str, paths: &[&str], priority: u8) -> LibraryItem {
    let body = ItemBody::Rule {
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        priority,
        text: format!("About {name}."),
    };
    item(name, body)
}

fn says(mut item: LibraryItem, new: &str) -> LibraryItem {
    if let ItemBody::Rule { text, .. } = &mut item.body {
        *text = new.into();
    }
    item
}

pub fn library() -> Vec<LibraryItem> {
    let money = rule("Money and rounding", &["**/*"], 80);
    let persistence = rule("Persistence", &["src/db/**"], 60);
    vec![
        says(money, "Store money as whole minor units."),
        says(persistence, "Every schema change is a new migration."),
        item(
            "Acme Platform",
            ItemBody::Instructions {
                file: InstructionFile::Claude,
                text: "Invoices, payments and the tools around them.".into(),
            },
        ),
        item(
            "For every tool",
            ItemBody::Instructions {
                file: InstructionFile::Agents,
                text: "Run the narrowest test that proves the change.".into(),
            },
        ),
        item(
            "migration-reviewer",
            ItemBody::Agent {
                description: "Checks migrations: locks, lost data".into(),
                model: Some("sonnet".into()),
                tools: vec!["Read".into(), "Grep".into()],
                text: "Look for locks.".into(),
            },
        ),
        item(
            "release-notes",
            ItemBody::Skill {
                description: "Turns finished tasks into release notes".into(),
                tags: vec![],
                text: "One line for each task.".into(),
                files: vec![],
            },
        ),
        item(
            "/check-module",
            ItemBody::Command {
                description: String::new(),
                argument_hint: "[module]".into(),
                text: "Run the tests of $ARGUMENTS.".into(),
            },
        ),
        item(
            "Test changed modules",
            ItemBody::Hook {
                event: "Stop".into(),
                matcher: String::new(),
                command: "make test".into(),
                timeout_secs: Some(120),
                status_message: "Testing".into(),
                known_failures: String::new(),
                files: vec![],
            },
        ),
        item(
            "tickets",
            ItemBody::McpServer {
                server: McpServer::Stdio {
                    command: "tickets-mcp".into(),
                    args: vec!["--read-only".into()],
                    env: BTreeMap::from([("TOKEN".into(), "${TICKETS_TOKEN}".into())]),
                },
            },
        ),
        item(
            "Project map",
            ItemBody::Context {
                path: "docs/project-map.md".into(),
                text: "billing-api owns invoices.".into(),
            },
        ),
        item(
            "Pull request",
            ItemBody::Template {
                text: "## What changed\n## Why".into(),
            },
        ),
        item(
            "Invoices: create",
            ItemBody::Request {
                text: "POST {{baseUrl}}/invoices\nAuthorization: Bearer {{token}}".into(),
            },
        ),
    ]
}

pub fn file<'a>(made: &'a ProjectFiles, path: &str) -> &'a LibraryFile {
    let found = made.files.iter().find(|f| f.path == path);
    found.unwrap_or_else(|| panic!("no {path}"))
}

/// What a file says that is Lodestone's as a whole.
pub fn text_of<'a>(made: &'a ProjectFiles, path: &str) -> &'a str {
    match &file(made, path).content {
        Content::Whole(text) => text,
        other => panic!("{path} is not a whole file: {other:?}"),
    }
}
