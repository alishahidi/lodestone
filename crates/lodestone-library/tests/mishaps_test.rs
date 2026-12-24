//! What a fresh review found: files and folders that are not as one expects, and work that stops in the middle.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;

use common::item;
use common::project::{claude, rule, Setup};
use lodestone_domain::{ItemBody, ItemFile, LibraryItem, McpServer, SourceKind};
use lodestone_library::{
    beside_library, draft_pack, find_secret, look_at, take, write_pack, Choice, FoundState,
    KnownHere, LibraryError, SessionLibrary,
};
use lodestone_store::ItemDraft;

fn hook(name: &str, command: &str, matcher: &str, files: Vec<ItemFile>) -> LibraryItem {
    item(
        name,
        ItemBody::Hook {
            event: "PostToolUse".into(),
            matcher: matcher.into(),
            command: command.into(),
            timeout_secs: None,
            status_message: String::new(),
            known_failures: String::new(),
            files,
        },
    )
}
fn script(text: &str, executable: bool) -> Vec<ItemFile> {
    vec![ItemFile {
        path: "check.sh".into(),
        text: text.into(),
        executable,
    }]
}
async fn set_body(s: &Setup, name: &str, body: ItemBody) {
    let i = s.item(name).await;
    let d = ItemDraft {
        name: i.name,
        used_by: i.used_by,
        body,
    };
    s.store
        .update_library_item(&i.id, i.version, d)
        .await
        .expect("the test can be set up");
}

#[tokio::test]
async fn agents_md_stays_read_after_the_user_adds_a_line_to_claude_md() {
    let s = Setup::new(vec![claude("Library text.")]).await;
    s.write("AGENTS.md", "Never touch the ledger.\n");
    s.apply(Choice::default()).await;
    assert!(s.read("CLAUDE.md").contains("@AGENTS.md"));
    let own = format!("My own note.\n\n{}", s.read("CLAUDE.md"));
    s.write("CLAUDE.md", &own);
    s.apply(Choice::default()).await;
    assert!(
        s.read("CLAUDE.md").contains("@AGENTS.md"),
        "AGENTS.md is not read any more"
    );
}

#[tokio::test]
async fn words_on_the_line_of_a_mark_are_kept() {
    let s = Setup::new(vec![claude("One.")]).await;
    s.write("CLAUDE.md", "Mine.\n");
    s.apply(Choice::default()).await;
    s.write(
        "CLAUDE.md",
        &format!("{}Use tabs, please.\n", s.read("CLAUDE.md").trim_end()),
    );
    s.say("Acme Platform", "Two.").await;
    s.apply(Choice::default()).await;
    assert!(s.read("CLAUDE.md").contains("Use tabs, please."));
}

#[cfg(unix)]
#[tokio::test]
async fn a_script_with_repaired_line_ends_reaches_the_project() {
    let s = Setup::new(vec![hook(
        "Check",
        ".claude/hooks/check.sh",
        "",
        script("#!/bin/sh\r\ntrue\r\n", true),
    )])
    .await;
    s.apply(Choice::default()).await;
    set_body(
        &s,
        "Check",
        hook(
            "Check",
            ".claude/hooks/check.sh",
            "",
            script("#!/bin/sh\ntrue\n", true),
        )
        .body,
    )
    .await;
    s.apply(Choice::default()).await;
    let run = Command::new(s.root.join(".claude/hooks/check.sh")).output();
    assert!(run.unwrap().status.success());
    assert!(!s.read(".claude/hooks/check.sh").contains('\r'));
}

#[cfg(unix)]
#[tokio::test]
async fn a_script_that_becomes_a_program_can_be_started() {
    use std::os::unix::fs::PermissionsExt;
    let s = Setup::new(vec![hook(
        "Check",
        ".claude/hooks/check.sh",
        "",
        script("#!/bin/sh\ntrue\n", false),
    )])
    .await;
    s.apply(Choice::default()).await;
    set_body(
        &s,
        "Check",
        hook(
            "Check",
            ".claude/hooks/check.sh",
            "",
            script("#!/bin/sh\ntrue\n", true),
        )
        .body,
    )
    .await;
    s.apply(Choice::default()).await;
    let mode = fs::metadata(s.root.join(".claude/hooks/check.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111, "mode {mode:o}");
}

#[cfg(unix)]
#[tokio::test]
async fn an_undo_that_fails_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let doc = item(
        "Map",
        ItemBody::Context {
            path: "docs/map.md".into(),
            text: "New map.".into(),
        },
    );
    let s = Setup::new(vec![claude("One."), doc]).await;
    s.write("CLAUDE.md", "Mine.\n");
    s.write("docs/map.md", "Old map.\n");
    s.apply(Choice {
        only: None,
        replace: vec!["docs/map.md".into()],
    })
    .await;
    let applied = s.files();
    let last = s.library().last_apply().await.unwrap().unwrap();
    let docs = s.root.join("docs");
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o555)).unwrap();
    let first = s.library().undo(&last.id).await;
    fs::set_permissions(&docs, fs::Permissions::from_mode(0o755)).unwrap();
    let changed: Vec<_> = s
        .files()
        .into_iter()
        .filter(|(p, t)| applied.get(p) != Some(t))
        .map(|(p, _)| p)
        .collect();
    assert!(first.is_err());
    assert!(changed.is_empty(), "{changed:?}");
    // The second try can do all of it.
    assert!(s.library().undo(&last.id).await.unwrap().left.is_empty());
}

#[tokio::test]
async fn a_replaced_hook_keeps_the_other_hooks_of_its_group() {
    let s = Setup::new(vec![hook("Check", "make lint", "Edit", vec![])]).await;
    s.write(".claude/settings.json", r#"{"hooks":{"PostToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"make lint","timeout":5},{"type":"command","command":"./my-own.sh"}]}]}}"#);
    s.apply(Choice {
        only: None,
        replace: vec![".claude/settings.json".into()],
    })
    .await;
    assert!(s.read(".claude/settings.json").contains("my-own.sh"));
}

#[tokio::test]
async fn an_imported_claude_md_is_not_said_twice_beside_another_item() {
    let s = Setup::new(vec![]).await;
    s.write("CLAUDE.md", "# Billing\nUse whole cents.\n");
    let look = look_at(SourceKind::Folder, &s.project.root_path)
        .await
        .unwrap();
    let ws = s.project.workspace_id.clone();
    let beside = beside_library(&s.store, Some(&ws), &look).await.unwrap();
    take(&s.store, &ws, &look, &[0], &beside.stamp)
        .await
        .unwrap();
    s.add(claude("Workspace wide text.")).await;
    s.apply(Choice::default()).await;
    assert_eq!(s.read("CLAUDE.md").matches("Use whole cents.").count(), 1);
}

#[tokio::test]
async fn removing_a_source_does_not_delete_an_item_the_user_had_before() {
    let s = Setup::new(vec![rule("Java style", "Mine, written long ago.")]).await;
    let from = tempfile::tempdir().unwrap();
    fs::create_dir_all(from.path().join(".claude/rules")).unwrap();
    fs::write(from.path().join(".claude/rules/java-style.md"), "Theirs.\n").unwrap();
    let ws = s.project.workspace_id.clone();
    let look = look_at(SourceKind::Folder, from.path().to_str().unwrap())
        .await
        .unwrap();
    let beside = beside_library(&s.store, Some(&ws), &look).await.unwrap();
    take(&s.store, &ws, &look, &[0], &beside.stamp)
        .await
        .unwrap();
    let source = s.store.library_sources(&ws).await.unwrap().remove(0);
    let left = s.store.remove_library_source(&source.id).await.unwrap();
    assert_eq!(left, ["Java style"]);
    assert_eq!(
        s.item("Java style").await.body.text(),
        Some("Mine, written long ago.")
    );
}

#[tokio::test]
async fn an_update_with_a_renamed_item_can_be_taken() {
    // The source has A. The user renames it to B. The source then also has a B.
    let s = Setup::new(vec![]).await;
    let from = tempfile::tempdir().unwrap();
    let rules = from.path().join(".claude/rules");
    fs::create_dir_all(&rules).unwrap();
    fs::write(rules.join("alpha.md"), "One.\n").unwrap();
    let ws = s.project.workspace_id.clone();
    let at = from.path().to_str().unwrap();
    let look = look_at(SourceKind::Folder, at).await.unwrap();
    let beside = beside_library(&s.store, Some(&ws), &look).await.unwrap();
    take(&s.store, &ws, &look, &[0], &beside.stamp)
        .await
        .unwrap();
    let i = s.item("Alpha").await;
    s.store
        .update_library_item(
            &i.id,
            i.version,
            ItemDraft {
                name: "Beta".into(),
                used_by: None,
                body: i.body,
            },
        )
        .await
        .unwrap();
    fs::write(rules.join("alpha.md"), "One, new.\n").unwrap();
    fs::write(rules.join("beta.md"), "Another.\n").unwrap();
    let look = look_at(SourceKind::Folder, at).await.unwrap();
    let beside = beside_library(&s.store, Some(&ws), &look).await.unwrap();
    // The library has a file of that name already, but the item that was renamed can go on.
    let states: Vec<_> = beside.items.iter().map(|i| i.state).collect();
    assert_eq!(states, [FoundState::Updated, FoundState::Refused]);
    take(&s.store, &ws, &look, &[0], &beside.stamp)
        .await
        .unwrap();
    assert_eq!(s.item("Beta").await.body.text(), Some("One, new."));
}

#[test]
fn secrets_are_refused_before_they_are_saved() {
    let request = |t: &str| ItemBody::Request { text: t.into() };
    let env = |n: &str, v: &str| ItemBody::McpServer {
        server: McpServer::Stdio {
            command: "x".into(),
            args: vec![],
            env: BTreeMap::from([(n.into(), v.into())]),
        },
    };
    let args = |a: &[&str]| ItemBody::McpServer {
        server: McpServer::Stdio {
            command: "x".into(),
            args: a.iter().map(|s| s.to_string()).collect(),
            env: BTreeMap::new(),
        },
    };
    let opaque = "9f86d081884c7d659a2feaa0c55ad015";
    let cases = [
        (
            "request bearer",
            request(&format!(
                "GET https://api.acme.test/x\nAuthorization: Bearer {opaque}"
            )),
        ),
        (
            "request basic",
            request("GET https://api.acme.test/x\nAuthorization: Basic YWRtaW46aHVudGVyMg=="),
        ),
        (
            "request x-api-key",
            request(&format!("GET https://api.acme.test/x\nX-Api-Key: {opaque}")),
        ),
        ("env JIRA_TOKEN", env("JIRA_TOKEN", opaque)),
        ("env GITHUB_PAT", env("GITHUB_PAT", opaque)),
        ("args --api-key=", args(&[&format!("--api-key={opaque}")])),
        ("args --api-key v", args(&["--api-key", opaque])),
        ("args --token=", args(&[&format!("--token={opaque}")])),
        ("yaml password:", request("password: hunter2hunter2")),
        (
            "url ?token=",
            ItemBody::McpServer {
                server: McpServer::Http {
                    url: format!("https://mcp.acme.test/x?token={opaque}"),
                    headers: BTreeMap::new(),
                },
            },
        ),
        (
            "header Private-Token",
            ItemBody::McpServer {
                server: McpServer::Http {
                    url: "https://mcp.acme.test".into(),
                    headers: BTreeMap::from([("Private-Token".into(), opaque.into())]),
                },
            },
        ),
    ];
    let missed: Vec<_> = cases
        .iter()
        .filter(|(_, b)| find_secret(b).is_none())
        .map(|(n, _)| *n)
        .collect();
    let mut packed = vec![];
    for (n, b) in &cases {
        if draft_pack(&[&item(n, b.clone())], &KnownHere::read(&[]))
            .is_ok_and(|d| d.findings.is_empty())
        {
            packed.push(*n);
        }
    }
    assert!(missed.is_empty());
}

fn leaks(env_file: &str, text: &str) -> bool {
    let p = tempfile::tempdir().expect("the test can be set up");
    fs::write(p.path().join(".env"), env_file).expect("the test can be set up");
    let i = item("T", ItemBody::Template { text: text.into() });
    draft_pack(&[&i], &KnownHere::read(&[p.path()]))
        .expect("the test can be set up")
        .findings
        .is_empty()
}

#[test]
fn env_values_do_not_leave_with_a_pack() {
    let v = "Zq81-kkP2-vv09-xyzw";
    assert!(!leaks(&format!("API_TOKEN={v}\n"), v), "control");
    let mut out = vec![];
    for (n, f) in [
        ("comment", format!("API_TOKEN={v} # from Bob\n")),
        ("quoted comment", format!("API_TOKEN=\"{v}\" # from Bob\n")),
        ("bom", format!("\u{feff}API_TOKEN={v}\n")),
        ("DB_PASS", format!("DB_PASS={}\n", "correcthorse")),
    ] {
        let text = if n == "DB_PASS" { "correcthorse" } else { v };
        if leaks(&f, text) {
            out.push(n);
        }
    }
    #[cfg(unix)]
    {
        let p = tempfile::tempdir().unwrap();
        fs::write(p.path().join("shared"), format!("API_TOKEN={v}\n")).unwrap();
        fs::create_dir(p.path().join("app")).unwrap();
        std::os::unix::fs::symlink("../shared", p.path().join("app/.env")).unwrap();
        let i = item("T", ItemBody::Template { text: v.into() });
        if draft_pack(&[&i], &KnownHere::read(&[&p.path().join("app")]))
            .unwrap()
            .findings
            .is_empty()
        {
            out.push("linked .env");
        }
    }
    assert!(out.is_empty(), "leaked: {out:?}");
}

#[test]
fn private_hosts_do_not_leave_with_a_pack() {
    let none = KnownHere::read(&[]);
    let mut out = vec![];
    for t in [
        "mongodb+srv://db.acme.internal/x",
        "rediss://cache.acme.internal/0",
        "amqps://q.acme.internal/x",
        "grpc://pay.acme.internal/x",
        "https://wiki.acme.internal/x",
    ] {
        let i = item("T", ItemBody::Template { text: t.into() });
        if draft_pack(&[&i], &none).unwrap().findings.is_empty() {
            out.push(t.to_owned());
        }
    }
    for name in ["type", "event", "file", "kind"] {
        let i = item(
            "S",
            ItemBody::McpServer {
                server: McpServer::Stdio {
                    command: "x".into(),
                    args: vec![],
                    env: BTreeMap::from([(name.into(), "https://wiki.acme.internal/x".into())]),
                },
            },
        );
        if draft_pack(&[&i], &none).unwrap().findings.is_empty() {
            out.push(format!("env {name}"));
        }
    }
    assert!(out.is_empty(), "leaked: {out:?}");
}

#[test]
fn a_newer_pack_is_not_written_over() {
    let f = tempfile::tempdir().unwrap();
    fs::create_dir_all(f.path().join("pack")).unwrap();
    fs::write(
        f.path().join("pack/pack.json"),
        r#"{"lodestone_pack":9,"name":"x","items":[],"future":1}"#,
    )
    .unwrap();
    let r = item("A", ItemBody::Template { text: "x".into() });
    let d = draft_pack(&[&r], &KnownHere::read(&[])).unwrap();
    assert!(write_pack(f.path(), "Pack", &d, false, true).is_err());
}

#[cfg(unix)]
#[test]
fn a_program_in_a_replaced_pack_is_a_program() {
    use std::os::unix::fs::PermissionsExt;
    let f = tempfile::tempdir().unwrap();
    let none = KnownHere::read(&[]);
    for exec in [false, true] {
        let h = hook("Check", "x", "", script("true\n", exec));
        write_pack(
            f.path(),
            "Pack",
            &draft_pack(&[&h], &none).unwrap(),
            false,
            true,
        )
        .unwrap();
    }
    let mode = fs::metadata(f.path().join("pack/hooks/check/check.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111, "{mode:o}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_hostile_folder_is_read_quickly() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path().join(".claude");
    fs::create_dir_all(r.join("rules")).unwrap();
    fs::create_dir_all(r.join("skills/s")).unwrap();
    fs::write(r.join("skills/s/SKILL.md"), "---\ndescription: d\n---\nGo.").unwrap();
    for p in ["rules/fifo.md", "skills/s/fifo"] {
        assert!(Command::new("mkfifo")
            .arg(r.join(p))
            .status()
            .unwrap()
            .success());
    }
    std::os::unix::fs::symlink("/dev/zero", r.join("rules/zero.md")).unwrap();
    std::os::unix::fs::symlink("/etc", r.join("skills/etc")).unwrap();
    fs::write(r.join("settings.json"), r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":".claude/hooks/../../../../../../etc/passwd"}]}]}}"#).unwrap();
    fs::write(
        r.join("rules/evil.md"),
        format!("---\nx: [{}\n---\nT", "\"a\",".repeat(150_000)),
    )
    .unwrap();
    fs::write(
        r.join("rules/brackets.md"),
        format!("---\nx: [{}]\n---\nT", "a,".repeat(400_000)),
    )
    .unwrap();
    let t = std::time::Instant::now();
    let look = look_at(SourceKind::Folder, d.path().to_str().unwrap())
        .await
        .unwrap();
    assert!(t.elapsed().as_secs() < 5);
    assert!(!format!("{look:?}").contains("root:"));
}

#[tokio::test]
async fn crlf_no_end_bom_and_bad_bytes_survive() {
    for own in [
        "a\r\nb",
        "a\nb",
        "\u{feff}a\n",
        "a\n\n\n",
        "```\n<!-- x -->\n```",
    ] {
        let s = Setup::new(vec![claude("Lib.")]).await;
        s.write("CLAUDE.md", own);
        s.apply(Choice::default()).await;
        assert!(s.read("CLAUDE.md").starts_with(own));
        let undone = s.undo().await;
        assert_eq!((s.read("CLAUDE.md").as_str(), undone.left.len()), (own, 0));
    }
    let s = Setup::new(vec![claude("Lib."), hook("H", "x", "", vec![])]).await;
    fs::write(s.root.join("CLAUDE.md"), b"caf\xe9\n").unwrap();
    s.write(".claude/settings.json", "{\n // mine\n \"model\": \"x\"\n}");
    s.apply(Choice {
        only: None,
        replace: vec!["CLAUDE.md".into(), ".claude/settings.json".into()],
    })
    .await;
    assert_eq!(fs::read(s.root.join("CLAUDE.md")).unwrap(), b"caf\xe9\n");
    assert!(s.read(".claude/settings.json").contains("// mine"));
}

#[tokio::test]
async fn two_documents_that_cannot_both_be_there_do_not_block_the_rest() {
    let doc = |n: &str, p: &str| {
        item(
            n,
            ItemBody::Context {
                path: p.into(),
                text: "x".into(),
            },
        )
    };
    let s = Setup::new(vec![
        claude("One."),
        doc("A", "docs/a.md"),
        doc("B", "docs/a.md/b.md"),
    ])
    .await;
    let stamp = s.look().await.stamp;
    let r = s.library().apply(&stamp, &Choice::default()).await;
    assert!(r.is_ok(), "{r:?}");
}

#[tokio::test]
async fn two_applies_at_once_write_only_once() {
    let s = Setup::new(vec![claude("One."), rule("A", "x")]).await;
    let stamp = s.look().await.stamp;
    let (l, c) = (s.library(), Choice::default());
    let (a, b) = tokio::join!(l.apply(&stamp, &c), l.apply(&stamp, &c));
    assert!(a.is_ok() && matches!(b, Err(LibraryError::Changed)));
}

#[tokio::test]
async fn after_a_crash_in_the_middle_everything_can_go_back() {
    let s = Setup::new(vec![claude("One."), rule("A", "x")]).await;
    s.write("CLAUDE.md", "Mine.\n");
    s.apply(Choice::default()).await;
    // As if the program had died before CLAUDE.md and before the database.
    s.write("CLAUDE.md", "Mine.\n");
    s.store
        .set_library_files(&s.project.id, &BTreeMap::new())
        .await
        .unwrap();
    s.undo().await;
    assert_eq!(
        s.files(),
        BTreeMap::from([("CLAUDE.md".to_owned(), "Mine.\n".to_owned())])
    );
}

#[test]
fn tagged_skills_know_capitals_overrides_and_spaces() {
    let skill = |n: &str, t: &[&str]| {
        item(
            n,
            ItemBody::Skill {
                description: "d".into(),
                tags: t.iter().map(|t| t.to_string()).collect(),
                text: "Go.".into(),
                files: vec![ItemFile {
                    path: "my scripts/a b.sh".into(),
                    text: "x".into(),
                    executable: true,
                }],
            },
        )
    };
    let s = skill("Größe 🚀", &["#DB "]);
    let tags = vec!["Db".to_owned()];
    let d = tempfile::tempdir().unwrap();
    let made = SessionLibrary::new(std::slice::from_ref(&s), &[], "p", &tags);
    made.write(&d.path().join("with space")).unwrap();
    assert!(d
        .path()
        .join("with space/skills/größe/my scripts/a b.sh")
        .is_file());
    let mut own = s.clone();
    own.id = "own".into();
    own.project_id = Some("p".into());
    own.overrides_id = Some(s.id.clone());
    own.enabled = false;
    assert!(SessionLibrary::new(&[s.clone(), own.clone()], &[], "p", &tags).is_empty());
    assert!(!SessionLibrary::new(&[s, own], &[], "q", &tags).is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn an_undo_gives_a_file_back_to_the_same_people() {
    use std::os::unix::fs::PermissionsExt;
    let s = Setup::new(vec![claude("One.")]).await;
    s.write("CLAUDE.md", "Mine.\n");
    let file = s.root.join("CLAUDE.md");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    s.apply(Choice::default()).await;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    s.undo().await;
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[tokio::test]
async fn a_source_with_too_many_items_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let rules = d.path().join(".claude/rules");
    fs::create_dir_all(&rules).unwrap();
    for n in 0..1001 {
        fs::write(rules.join(format!("r{n}.md")), "x").unwrap();
    }
    let look = look_at(SourceKind::Folder, d.path().to_str().unwrap()).await;
    assert!(look.unwrap_err().to_string().contains("more than 1000"));
}

#[test]
fn a_secret_in_two_arguments_does_not_get_into_a_pack() {
    let server = McpServer::Stdio {
        command: "x".into(),
        args: vec!["--api-key".into(), "9f86d081884c7d659a2f".into()],
        env: BTreeMap::new(),
    };
    let one = item("Tickets", ItemBody::McpServer { server });
    let draft = draft_pack(&[&one], &KnownHere::read(&[]));
    assert!(draft.unwrap_err().to_string().contains("holds a secret"));
}
