//! Whether the real Claude Code gets the library without a file in the project.

use std::path::Path;
use std::process::{Command, Stdio};

use lodestone_domain::library::default_order;
use lodestone_domain::{InstructionFile, ItemBody, ItemFile, LibraryItem};
use lodestone_guard::{settings, Rules, HOOK_PROGRAM};
use lodestone_library::SessionLibrary;
use lodestone_runner::RunSpec;

fn item(name: &str, body: ItemBody) -> LibraryItem {
    LibraryItem {
        id: name.into(),
        workspace_id: "acme".into(),
        project_id: None,
        overrides_id: None,
        source_id: None,
        name: name.into(),
        enabled: true,
        used_by: None,
        body,
        version: 1,
        created_at: 0,
        updated_at: 0,
    }
}

fn write(folder: &Path, path: &str, text: &str) {
    let place = folder.join(path);
    let above = place.parent().expect("the file has a folder");
    std::fs::create_dir_all(above).expect("the test can be set up");
    std::fs::write(place, text).expect("the test can be set up");
}

/// `cargo build -p lodestone-hook`, and then
/// `cargo test -p lodestone-orchestrator --test library_test -- --ignored --nocapture`.
#[test]
#[ignore = "real claude, spends tokens"]
fn real_claude_gets_the_library_without_files_in_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("api");
    write(&project, "src/A.java", "class A {}\n");
    write(&project, "web/a.ts", "export {};\n");
    // The guard asks git what changed.
    let made = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&project)
        .status();
    assert!(made.unwrap().success());
    let rule = |path: &str, word: &str| ItemBody::Rule {
        paths: vec![path.into()],
        priority: 50,
        text: format!("The codeword of the rule is {word}."),
    };
    let hook = ItemBody::Hook {
        event: "Stop".into(),
        matcher: String::new(),
        command: "sh .claude/hooks/mark.sh".into(),
        timeout_secs: Some(10),
        status_message: String::new(),
        known_failures: String::new(),
        files: vec![ItemFile {
            path: "mark.sh".into(),
            text: "touch hook-ran\n".into(),
            executable: false,
        }],
    };
    let items = [
        item(
            "agents",
            ItemBody::Instructions {
                file: InstructionFile::Agents,
                text: "The codeword of the project is PEAR.".into(),
            },
        ),
        item("java", rule("api/**/*.java", "LIME")),
        item("web", rule("api/web/**", "GRAPE")),
        item(
            "word",
            ItemBody::Skill {
                description: "Says the codeword of the skill.".into(),
                tags: vec![],
                text: "The codeword of the skill is PLUM.".into(),
                files: vec![],
            },
        ),
        item("mark", hook),
    ];
    let library = SessionLibrary::new(&items, &default_order(), "api", &[]);
    let given = library.write(&dir.path().join("kit")).unwrap();
    let rules = Rules {
        folder: project.clone(),
        own: "/work/api".into(),
        scope: vec!["**".into()],
        path_rules: library.path_rules().to_vec(),
        told: Some(dir.path().join("told.txt")),
        ..Rules::default()
    };
    let path = dir.path().join("rules.json");
    rules.save(&path).unwrap();
    // Tests run one folder below the programs.
    let own = std::env::current_exe().unwrap();
    let programs = own.parent().and_then(Path::parent).unwrap();

    let mut spec = RunSpec::new(
        &project,
        "Read src/A.java. Use the skill `lodestone:word`. Then list every codeword that you were told, one on each line.",
    );
    spec.model = Some("haiku".into());
    spec.max_turns = Some(6);
    spec.tools = vec!["Read".into(), "Skill".into()];
    spec.allowed_tools = spec.tools.clone();
    spec.setting_sources = vec!["project".into(), "local".into()];
    spec.append_system_prompt_file = given.instructions;
    spec.plugin = given.plugin;
    spec.settings = Some(settings(&programs.join(HOOK_PROGRAM), &path));
    let output = Command::new("claude")
        .args(spec.to_args())
        .arg(&spec.prompt)
        .current_dir(&project)
        .stdin(Stdio::null())
        .output()
        .expect("claude runs");
    let stream = String::from_utf8_lossy(&output.stdout);
    let mut lines = stream.lines().filter_map(|l| serde_json::from_str(l).ok());
    let result = lines
        .rfind(|l: &serde_json::Value| l["type"] == "result")
        .unwrap_or_else(|| panic!("{stream}{}", String::from_utf8_lossy(&output.stderr)));
    let said = result["result"].as_str().unwrap_or_default();
    println!("{said}\ncost: ${}", result["total_cost_usd"]);
    for word in ["PEAR", "LIME", "PLUM"] {
        assert!(said.contains(word), "{word}: {said}");
    }
    assert!(!said.contains("GRAPE"), "no such file was used: {said}");
    assert!(project.join("hook-ran").exists());
    assert!(!project.join(".claude").exists());
}
