//! What a project gets from a library with an item of every kind.

mod common;

use common::{file, item, library, rule, text_of};
use lodestone_domain::library::default_order;
use lodestone_domain::{InstructionFile, ItemBody, LibraryItem};
use lodestone_library::{project_files, Content, ProjectFiles};
use serde_json::json;

fn files_of(items: &[LibraryItem]) -> ProjectFiles {
    project_files(items, &default_order(), "api")
}

#[test]
fn every_kind_becomes_the_file_that_claude_code_reads() {
    let made = files_of(&library());
    assert_eq!(made.problems, Vec::<String>::new());
    let paths: Vec<_> = made.files.iter().map(|f| f.path.as_str()).collect();
    let expected = [
        ".claude/agents/migration-reviewer.md",
        ".claude/commands/check-module.md",
        ".claude/requests/invoices-create.http",
        ".claude/rules/lodestone-lookup.md",
        ".claude/rules/lodestone-order.md",
        ".claude/rules/money-and-rounding.md",
        ".claude/rules/persistence.md",
        ".claude/settings.json",
        ".claude/skills/release-notes/SKILL.md",
        ".claude/templates/pull-request.md",
        ".mcp.json",
        "AGENTS.md",
        "CLAUDE.md",
        "docs/project-map.md",
    ];
    assert_eq!(paths, expected);

    // For every file, so it has no paths and is always there.
    assert_eq!(
        text_of(&made, ".claude/rules/money-and-rounding.md"),
        "Store money as whole minor units.\n"
    );
    assert_eq!(
        text_of(&made, ".claude/rules/persistence.md"),
        "---\npaths:\n  - \"src/db/**\"\n---\n\nEvery schema change is a new migration.\n"
    );
    assert_eq!(
        text_of(&made, ".claude/agents/migration-reviewer.md"),
        "---\nname: \"migration-reviewer\"\ndescription: \"Checks migrations: locks, lost data\"\n\
         model: \"sonnet\"\ntools:\n  - \"Read\"\n  - \"Grep\"\n---\n\nLook for locks.\n"
    );
    assert_eq!(
        text_of(&made, ".claude/commands/check-module.md"),
        "---\nargument-hint: \"[module]\"\n---\n\nRun the tests of $ARGUMENTS.\n"
    );
    let lookup = text_of(&made, ".claude/rules/lodestone-lookup.md");
    for line in [
        "- `docs/project-map.md`: Project map\n",
        "- `.claude/templates/pull-request.md`: Pull request\n",
        "- `.claude/requests/invoices-create.http`: Invoices: create\n",
    ] {
        assert!(lookup.contains(line), "{line}");
    }
}

#[test]
fn hooks_and_servers_are_values_for_files_of_the_project() {
    let made = files_of(&library());
    let hooks = json!({ "hooks": { "Stop": [{ "hooks": [{
        "type": "command", "command": "make test", "timeout": 120, "statusMessage": "Testing"
    }] }] } });
    let settings = file(&made, ".claude/settings.json");
    assert_eq!(settings.content, Content::Values(hooks));
    assert_eq!(settings.items, ["Test changed modules"]);
    let servers = json!({ "mcpServers": { "tickets": {
        "type": "stdio", "command": "tickets-mcp", "args": ["--read-only"], "env": { "TOKEN": "${TICKETS_TOKEN}" }
    } } });
    assert_eq!(file(&made, ".mcp.json").content, Content::Values(servers));

    // Two hooks for one event stand side by side, by name, and a matcher is kept.
    let hook = |name: &str, matcher: &str| {
        let body = ItemBody::Hook {
            event: "PreToolUse".into(),
            matcher: matcher.into(),
            command: name.into(),
            timeout_secs: None,
            status_message: String::new(),
            known_failures: String::new(),
        };
        item(name, body)
    };
    let made = files_of(&[hook("b", "Edit|Write"), hook("a", "")]);
    let plain = |command: &str| json!([{ "type": "command", "command": command }]);
    let expected = json!({ "hooks": { "PreToolUse": [
        { "hooks": plain("a") },
        { "matcher": "Edit|Write", "hooks": plain("b") },
    ] } });
    let settings = file(&made, ".claude/settings.json");
    assert_eq!(settings.content, Content::Values(expected));
}

#[test]
fn claude_md_names_agents_md_when_there_are_both() {
    let text = |name: &str, file: InstructionFile| {
        let text = format!("About {name}.");
        item(name, ItemBody::Instructions { file, text })
    };
    let (b, a) = (InstructionFile::Claude, InstructionFile::Agents);
    let part = |items: &[LibraryItem], path: &str| {
        let made = files_of(items);
        let file = made.files.into_iter().find(|f| f.path == path)?;
        Some(file.content)
    };
    let both = [text("Two", b), text("One", b), text("Other", a)];
    let expected = "@AGENTS.md\n\nAbout One.\n\nAbout Two.\n";
    assert_eq!(
        part(&both, "CLAUDE.md"),
        Some(Content::Part(expected.into()))
    );
    let expected = Content::Part("About Other.\n".into());
    assert_eq!(part(&both, "AGENTS.md"), Some(expected.clone()));
    // Alone it is read without help, and a CLAUDE.md would hide it.
    assert_eq!(part(&both[2..], "AGENTS.md"), Some(expected));
    assert_eq!(part(&both[2..], "CLAUDE.md"), None);
}

#[test]
fn a_rule_for_every_file_has_no_paths() {
    let scoped = |paths: &[&str]| {
        let made = files_of(&[rule("Style", paths, 40)]);
        text_of(&made, ".claude/rules/style.md").to_owned()
    };
    for every in [&[][..], &["**/*"], &["**"], &["src/**", "**/*"]] {
        assert_eq!(scoped(every), "About Style.\n", "{every:?}");
    }
    // A folder that is really named `[id]`, and a set of letters.
    let text = scoped(&["app/[id]/**"]);
    let paths = "paths:\n  - \"app/[id]/**\"\n  - \"app/\\\\[id\\\\]/**\"\n";
    assert!(text.contains(paths), "{text}");
}

#[test]
fn a_project_gets_only_what_it_uses() {
    let mut items = vec![
        rule("Style", &[], 40),
        rule("Style of api", &[], 40),
        rule("Web only", &[], 40),
        rule("Off", &[], 40),
    ];
    items[1].project_id = Some("api".into());
    items[1].overrides_id = Some("Style".into());
    items[1].name = "Style".into();
    items[2].used_by = Some(vec!["web".into()]);
    items[3].enabled = false;
    let made = files_of(&items);
    let paths: Vec<_> = made.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [".claude/rules/lodestone-order.md", ".claude/rules/style.md"]
    );
    assert_eq!(
        text_of(&made, ".claude/rules/style.md"),
        "About Style of api.\n"
    );
    // Nothing in the library, or nothing for this project, is nothing at all.
    assert_eq!(files_of(&[]), ProjectFiles::default());
    assert_eq!(files_of(&items[2..]), ProjectFiles::default());
}

#[test]
fn the_same_items_give_the_same_files() {
    let mut items = library();
    let made = files_of(&items);
    items.reverse();
    assert_eq!(files_of(&items), made);
}

#[test]
fn what_cannot_be_a_file_is_said() {
    let document = |name: &str, path: &str, text: &str| {
        let (path, text) = (path.into(), text.into());
        item(name, ItemBody::Context { path, text })
    };
    let made = files_of(&[
        document("Map", "docs/map.md", "First."),
        document("Other map", "Docs/Map.md", "Second."),
        document("Access", "docs/access.md", "DB_PASSWORD=hunter2"),
    ]);
    assert_eq!(text_of(&made, "docs/map.md"), "First.\n");
    assert_eq!(
        made.files.len(),
        2,
        "the document, and the list that names it"
    );
    assert!(!text_of(&made, ".claude/rules/lodestone-lookup.md").contains("Other map"));
    let expected = [
        "\"Access\" is left out: the text holds a secret.",
        "\"Other map\" is left out: another item is the file Docs/Map.md already.",
    ];
    assert_eq!(made.problems, expected);
}
