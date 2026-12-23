//! What a project gets from a library with an item of every kind.

mod common;

use common::{file, item, library, rule, text_of};
use lodestone_domain::library::default_order;
use lodestone_domain::{InstructionFile, ItemBody, ItemFile, LibraryItem};
use lodestone_library::{project_files, Content, ProjectFiles, SessionSkills};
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
            files: vec![],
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

fn beside(path: &str, text: &str) -> ItemFile {
    ItemFile {
        path: path.into(),
        text: text.into(),
        executable: path.ends_with(".sh"),
    }
}

fn skill(name: &str, tags: &[&str]) -> LibraryItem {
    let body = ItemBody::Skill {
        description: format!("About {name}"),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        text: "Read refs/form.md, then run scripts/check.sh.".into(),
        files: vec![
            beside("refs/form.md", "The form.\n"),
            beside("scripts/check.sh", "#!/bin/sh\n"),
        ],
    };
    item(name, body)
}

#[test]
fn a_skill_comes_with_its_files_and_one_with_tags_stays_out_of_the_project() {
    let items = [skill("release-notes", &[]), skill("migrations", &["db"])];
    let made = files_of(&items);
    let paths = made.files.iter().map(|f| (&f.path[..], f.executable));
    let expected = [
        (".claude/skills/release-notes/SKILL.md", false),
        (".claude/skills/release-notes/refs/form.md", false),
        (".claude/skills/release-notes/scripts/check.sh", true),
    ];
    assert_eq!(paths.collect::<Vec<_>>(), expected);
}

#[test]
fn a_task_gets_the_skills_with_its_tags() {
    let mut items = vec![
        skill("release-notes", &[]),
        skill("migrations", &["db", "sql"]),
        skill("Screens", &["ui"]),
        skill("Off", &["db"]),
        skill("Elsewhere", &["db"]),
    ];
    items[3].enabled = false;
    items[4].used_by = Some(vec!["web".into()]);
    let given = |tags: &[&str]| {
        let tags: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
        SessionSkills::for_task(&items, "api", &tags)
    };
    // The one without tags is in the project's folder.
    assert!(given(&["api"]).is_empty() && given(&["api"]).need_tool());

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("kit");
    given(&["DB"]).write(&folder).unwrap();
    let names = |of: &str| {
        let all = std::fs::read_dir(folder.join(of)).unwrap();
        let names = all.map(|f| f.unwrap().file_name().into_string().unwrap());
        names.collect::<Vec<_>>()
    };
    assert_eq!(names("skills"), ["migrations"]);
    let read = |path: &str| std::fs::read_to_string(folder.join(path)).unwrap();
    assert!(read("skills/migrations/SKILL.md").contains("name: \"migrations\""));
    assert_eq!(read("skills/migrations/refs/form.md"), "The form.\n");
    let about: serde_json::Value =
        serde_json::from_str(&read(".claude-plugin/plugin.json")).unwrap();
    assert_eq!(about["name"], "lodestone");
    let script = folder.join("skills/migrations/scripts/check.sh");
    assert_eq!(lodestone_files::is_executable(&script), cfg!(unix));

    // A project's own version counts, also when it is off there.
    let mut own = skill("migrations", &["db"]);
    own.project_id = Some("api".into());
    own.overrides_id = Some("migrations".into());
    own.enabled = false;
    let with_own = [items[1].clone(), own];
    let tags = ["db".to_owned()];
    let none = SessionSkills::for_task(&with_own, "api", &tags);
    assert!(none.is_empty() && !none.need_tool());
    assert!(!SessionSkills::for_task(&with_own, "web", &tags).is_empty());
}

#[test]
fn hooks_share_a_script_when_both_say_the_same() {
    let hook = |name: &str, text: &str| {
        let body = ItemBody::Hook {
            event: "Stop".into(),
            matcher: String::new(),
            command: format!(".claude/hooks/lib.sh {name}"),
            timeout_secs: None,
            status_message: String::new(),
            known_failures: String::new(),
            files: vec![beside("lib.sh", text)],
        };
        item(name, body)
    };
    let made = files_of(&[hook("a", "one\n"), hook("b", "one\n"), hook("c", "two\n")]);
    let script = file(&made, ".claude/hooks/lib.sh");
    assert_eq!(script.items, ["a", "b"]);
    assert!(script.executable);
    assert_eq!(made.problems.len(), 1, "{:?}", made.problems);
    assert!(made.problems[0].contains("of \"c\" is left out"));
}
