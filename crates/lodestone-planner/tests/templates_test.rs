//! Prompt templates: the built-in ones, a user's own, and what is wrong with a broken one.

use std::path::Path;

use lodestone_planner::templates::{Template, Templates};

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::create_dir_all(dir).expect("the test can be set up");
    std::fs::write(dir.join(name), text).expect("the test can be set up");
}

#[test]
fn every_built_in_template_is_complete() {
    let dir = tempfile::tempdir().unwrap();
    let templates = Templates::new(dir.path(), dir.path().join("prompts"));
    for template in Template::ALL {
        let loaded = templates.load(template).unwrap();
        let values: Vec<_> = template
            .placeholders()
            .iter()
            .map(|name| (*name, "VALUE"))
            .collect();
        let text = loaded.fill(&values);
        assert!(text.contains("VALUE") && !text.contains("{{"), "{text}");
    }
}

#[test]
fn the_first_folder_with_a_template_wins() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join(".lodestone/prompts");
    let user = dir.path().join("user");
    let templates = Templates::new(dir.path(), user.clone());
    let text = || {
        let loaded = templates.load(Template::Size).unwrap();
        loaded.fill(&[("request", "a dark theme")])
    };

    assert!(text().contains("a dark theme"));
    write(&user, "size.md", "user: {{request}}");
    assert_eq!(text(), "user: a dark theme");
    write(&project, "size.md", "project: {{request}}");
    assert_eq!(text(), "project: a dark theme");
}

#[test]
fn a_value_is_never_read_as_a_template() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "correct.md",
        "{{prompt}}|{{answer}}|{{problems}}",
    );
    let loaded = Templates::new(&dir.path().join("project"), dir.path().to_owned())
        .load(Template::Correct)
        .unwrap();
    let text = loaded.fill(&[
        ("prompt", "show {{answer}}"),
        ("answer", "{{problems}}"),
        ("problems", "none"),
    ]);
    assert_eq!(text, "show {{answer}}|{{problems}}|none");
}

#[test]
fn a_broken_template_names_the_file_and_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let templates = Templates::new(&dir.path().join("project"), dir.path().to_owned());
    let reason = |text: &str| {
        write(dir.path(), "size.md", text);
        templates.load(Template::Size).unwrap_err().to_string()
    };

    let missing = reason("How big is it?");
    assert!(missing.contains("size.md") && missing.contains("{{request}}"));
    let unknown = reason("{{request}} {{requst}}");
    assert!(unknown.contains("{{requst}}"), "{unknown}");
    // Braces that are not a placeholder belong to the user's text.
    write(dir.path(), "size.md", "{{request}} {{ x }} {{ {{}}");
    let loaded = templates.load(Template::Size).unwrap();
    assert_eq!(loaded.fill(&[("request", "R")]), "R {{ x }} {{ {{}}");

    std::fs::remove_file(dir.path().join("size.md")).unwrap();
    std::fs::create_dir(dir.path().join("size.md")).unwrap();
    let unreadable = templates.load(Template::Size).unwrap_err().to_string();
    assert!(unreadable.contains("size.md"), "{unreadable}");
}

#[cfg(unix)]
#[test]
fn a_projects_prompt_is_an_ordinary_small_file_of_its_own() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let (project, user) = (dir.path().join("project"), dir.path().join("user"));
    let prompts = project.join(".lodestone/prompts");
    let templates = Templates::new(&project, user.clone());
    let refused = || templates.load(Template::Size).unwrap_err().to_string();
    write(&dir.path().join("outside"), "size.md", "{{request}}");

    std::fs::create_dir_all(&prompts).unwrap();
    // Reading these would never end.
    symlink("/dev/zero", prompts.join("size.md")).unwrap();
    assert!(refused().contains("is a link"), "{}", refused());
    std::fs::remove_dir_all(&prompts).unwrap();
    symlink(dir.path().join("outside"), &prompts).unwrap();
    assert!(refused().contains("is a link"), "{}", refused());
    std::fs::remove_file(&prompts).unwrap();
    write(&prompts, "size.md", &"x".repeat(1024 * 1024 + 1));
    assert!(refused().contains("larger than 1 MB"), "{}", refused());
    std::fs::remove_dir_all(&prompts).unwrap();

    // Someone may keep their own prompts elsewhere, but not a device.
    std::fs::create_dir(&user).unwrap();
    symlink(dir.path().join("outside/size.md"), user.join("size.md")).unwrap();
    assert!(templates.load(Template::Size).is_ok());
    std::fs::remove_file(user.join("size.md")).unwrap();
    symlink("/dev/zero", user.join("size.md")).unwrap();
    assert!(refused().contains("not an ordinary file"), "{}", refused());
}
