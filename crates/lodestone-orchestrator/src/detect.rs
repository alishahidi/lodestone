//! Finds the commands that build, test and lint a project, from the files in its folder.

use std::path::Path;

use lodestone_domain::verify::CheckKind;
use lodestone_domain::VerifyCommands;
use serde_json::Value;

/// A command of the project, as one line for the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckCommand {
    /// What it checks.
    pub kind: CheckKind,
    /// The line.
    pub line: String,
}

impl CheckCommand {
    fn new(kind: CheckKind, line: impl Into<String>) -> Self {
        Self {
            kind,
            line: line.into(),
        }
    }
}

/// The commands for the project in `folder`, in the order to run them. `own` are the ones the user
/// chose, which win. `root` is the person's own folder, where a Python environment can be.
pub fn commands(folder: &Path, own: &VerifyCommands, root: &Path) -> Vec<CheckCommand> {
    let found = [
        cargo(folder),
        node(folder),
        maven(folder),
        gradle(folder),
        python(folder, root),
        go(folder),
    ]
    .concat();
    let mut commands = Vec::new();
    for (kind, chosen) in [
        (CheckKind::Install, None),
        (CheckKind::Build, own.build.as_ref()),
        (CheckKind::Test, own.test.as_ref()),
        (CheckKind::Lint, own.lint.as_ref()),
    ] {
        match chosen.map(|line| line.trim()) {
            Some("") => {}
            Some(line) => commands.push(CheckCommand::new(kind, line)),
            None => commands.extend(found.iter().filter(|c| c.kind == kind).cloned()),
        }
    }
    commands
}

fn cargo(folder: &Path) -> Vec<CheckCommand> {
    if !has(folder, "Cargo.toml") {
        return Vec::new();
    }
    // Clippy's warnings fail nothing here: a project that wants that says so in its own command.
    vec![
        CheckCommand::new(CheckKind::Build, "cargo build --workspace --all-targets"),
        CheckCommand::new(CheckKind::Test, "cargo test --workspace"),
        CheckCommand::new(CheckKind::Lint, "cargo clippy --workspace --all-targets"),
    ]
}

/// Projects of npm and pnpm. Only scripts that the project has are run.
fn node(folder: &Path) -> Vec<CheckCommand> {
    let Some(package) = read_json(folder, "package.json") else {
        return Vec::new();
    };
    let manager = package["packageManager"].as_str().unwrap_or_default();
    let pnpm = has(folder, "pnpm-lock.yaml") || manager.starts_with("pnpm@");
    if !pnpm && (has(folder, "yarn.lock") || has(folder, "bun.lock") || has(folder, "bun.lockb")) {
        return Vec::new();
    }
    let install = match (pnpm, has(folder, "package-lock.json")) {
        (true, _) => "pnpm install --frozen-lockfile --prefer-offline",
        (false, true) => "npm ci --prefer-offline --no-audit --no-fund",
        (false, false) => "npm install --no-package-lock --prefer-offline --no-audit --no-fund",
    };
    let mut commands = Vec::new();
    let some = |key: &str| package[key].as_object().is_some_and(|o| !o.is_empty());
    if some("dependencies") || some("devDependencies") || has(folder, "pnpm-workspace.yaml") {
        commands.push(CheckCommand::new(CheckKind::Install, install));
    }
    for (kind, name) in [
        (CheckKind::Build, "build"),
        (CheckKind::Test, "test"),
        (CheckKind::Lint, "lint"),
    ] {
        let script = package["scripts"][name].as_str().unwrap_or_default();
        // What `npm init` writes when there are no tests.
        if !script.trim().is_empty() && !script.contains("no test specified") {
            let program = if pnpm { "pnpm" } else { "npm" };
            commands.push(CheckCommand::new(kind, format!("{program} run {name}")));
        }
    }
    commands
}

fn maven(folder: &Path) -> Vec<CheckCommand> {
    if !has(folder, "pom.xml") {
        return Vec::new();
    }
    let program = wrapper(folder, "mvnw", "mvn");
    vec![
        CheckCommand::new(CheckKind::Build, format!("{program} -B -q test-compile")),
        CheckCommand::new(CheckKind::Test, format!("{program} -B -q test")),
    ]
}

fn gradle(folder: &Path) -> Vec<CheckCommand> {
    let files = ["build", "settings"].map(|n| [format!("{n}.gradle"), format!("{n}.gradle.kts")]);
    if !files.concat().iter().any(|f| has(folder, f)) {
        return Vec::new();
    }
    let program = wrapper(folder, "gradlew", "gradle");
    let line = |tasks: &str| format!("{program} --no-daemon --console=plain {tasks}");
    vec![
        CheckCommand::new(CheckKind::Build, line("classes testClasses")),
        CheckCommand::new(CheckKind::Test, line("test")),
    ]
}

fn python(folder: &Path, root: &Path) -> Vec<CheckCommand> {
    let project = read(folder, "pyproject.toml");
    let marks = [
        "pyproject.toml",
        "setup.py",
        "setup.cfg",
        "requirements.txt",
    ];
    let is_test = |name: &str| {
        matches!(name, "tests" | "test" | "conftest.py" | "pytest.ini")
            || (name.starts_with("test_") && name.ends_with(".py"))
    };
    let names = names(folder);
    let has_tests = names.iter().any(|n| is_test(n));
    let is_python = marks.iter().any(|m| has(folder, m))
        || names
            .iter()
            .any(|n| n.ends_with(".py") || n == "pytest.ini");
    if !is_python {
        return Vec::new();
    }
    let program = python_program(root);
    let mut commands = Vec::new();
    if has_tests {
        let line = format!("{program} -m pytest -q");
        commands.push(CheckCommand::new(CheckKind::Test, line));
    }
    if project.contains("[tool.ruff") || has(folder, "ruff.toml") || has(folder, ".ruff.toml") {
        let line = format!("{program} -m ruff check .");
        commands.push(CheckCommand::new(CheckKind::Lint, line));
    }
    commands
}

/// The Python of the project's own environment. Git ignores that folder, so a worktree has none.
fn python_program(root: &Path) -> String {
    for name in [".venv", "venv"] {
        for file in ["bin/python", "Scripts/python.exe"] {
            let program = root.join(name).join(file);
            if program.exists() {
                return quoted(&program.to_string_lossy());
            }
        }
    }
    if cfg!(windows) { "python" } else { "python3" }.into()
}

fn go(folder: &Path) -> Vec<CheckCommand> {
    if !has(folder, "go.mod") {
        return Vec::new();
    }
    vec![
        CheckCommand::new(CheckKind::Build, "go build ./..."),
        CheckCommand::new(CheckKind::Test, "go test ./..."),
        CheckCommand::new(CheckKind::Lint, "go vet ./..."),
    ]
}

/// The project's own copy of a build tool, or else the installed one.
fn wrapper(folder: &Path, script: &str, installed: &str) -> String {
    if cfg!(windows) {
        for ending in ["cmd", "bat"] {
            let name = format!("{script}.{ending}");
            if has(folder, &name) {
                return name;
            }
        }
    } else if has(folder, script) {
        // Through the shell: the file may have lost its mark as a program.
        return format!("sh ./{script}");
    }
    installed.into()
}

fn quoted(text: &str) -> String {
    if cfg!(windows) {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

fn has(folder: &Path, name: &str) -> bool {
    folder.join(name).is_file()
}

fn read(folder: &Path, name: &str) -> String {
    std::fs::read_to_string(folder.join(name)).unwrap_or_default()
}

fn read_json(folder: &Path, name: &str) -> Option<Value> {
    serde_json::from_str(&read(folder, name)).ok()
}

fn names(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines found for a project with these files. A name that ends with `/` is a folder.
    fn found(files: &[(&str, &str)], own: &VerifyCommands) -> Vec<String> {
        let dir = tempfile::tempdir().expect("the test can be set up");
        for (name, text) in files {
            let path = dir.path().join(name);
            if name.ends_with('/') {
                std::fs::create_dir_all(path).expect("the test can be set up");
            } else {
                std::fs::create_dir_all(path.parent().expect("it has a folder"))
                    .expect("the test can be set up");
                std::fs::write(path, text).expect("the test can be set up");
            }
        }
        let commands = commands(dir.path(), own, dir.path());
        let place = dir.path().display().to_string();
        let lines = commands.into_iter().map(|c| c.line.replace(&place, "ROOT"));
        lines.collect()
    }

    fn detected(files: &[(&str, &str)]) -> Vec<String> {
        found(files, &VerifyCommands::default())
    }

    #[test]
    fn a_folder_without_a_known_project_has_no_commands() {
        assert!(detected(&[("README.md", ""), ("tests/", "")]).is_empty());
    }

    #[test]
    fn cargo_and_go_have_fixed_commands() {
        let cargo = detected(&[("Cargo.toml", "")]);
        assert_eq!(cargo[1], "cargo test --workspace");
        assert_eq!(cargo.len(), 3);
        let go = detected(&[("go.mod", "")]);
        assert_eq!(go, ["go build ./...", "go test ./...", "go vet ./..."]);
    }

    #[test]
    fn node_runs_only_the_scripts_there_are() {
        let package = r#"{"scripts": {"build": "vite build", "test": "echo \"Error: no test specified\" && exit 1"},
            "devDependencies": {"vite": "7"}}"#;
        assert_eq!(
            detected(&[("package.json", package), ("package-lock.json", "")]),
            [
                "npm ci --prefer-offline --no-audit --no-fund",
                "npm run build"
            ]
        );
        let package = r#"{"scripts": {"test": "node --test", "lint": "eslint ."}}"#;
        assert_eq!(
            detected(&[("package.json", package), ("pnpm-lock.yaml", "")]),
            ["pnpm run test", "pnpm run lint"]
        );
        assert!(detected(&[("package.json", package), ("yarn.lock", "")]).is_empty());
        assert!(detected(&[("package.json", "{ broken")]).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn java_uses_the_projects_own_build_tool() {
        assert_eq!(detected(&[("pom.xml", "")])[1], "mvn -B -q test");
        assert_eq!(
            detected(&[("pom.xml", ""), ("mvnw", "")])[1],
            "sh ./mvnw -B -q test"
        );
        assert_eq!(
            detected(&[("build.gradle.kts", ""), ("gradlew", "")])[1],
            "sh ./gradlew --no-daemon --console=plain test"
        );
    }

    #[cfg(unix)]
    #[test]
    fn python_needs_tests_and_uses_the_projects_environment() {
        assert!(detected(&[("invoice.py", "")]).is_empty());
        assert_eq!(
            detected(&[("invoice.py", ""), ("test_invoice.py", "")]),
            ["python3 -m pytest -q"]
        );
        assert_eq!(
            detected(&[
                ("pyproject.toml", "[tool.ruff]\n"),
                ("tests/", ""),
                (".venv/bin/python", "")
            ]),
            [
                "'ROOT/.venv/bin/python' -m pytest -q",
                "'ROOT/.venv/bin/python' -m ruff check ."
            ]
        );
    }

    #[test]
    fn a_project_of_two_kinds_has_the_commands_of_both() {
        let package = r#"{"scripts": {"test": "vitest run"}}"#;
        let lines = detected(&[("Cargo.toml", ""), ("package.json", package)]);
        assert_eq!(
            lines[1..3],
            ["cargo test --workspace", "npm run test"].map(String::from)
        );
    }

    #[test]
    fn what_the_user_chose_wins() {
        let own = VerifyCommands {
            build: Some(String::new()),
            test: Some(" make test ".into()),
            lint: None,
        };
        assert_eq!(
            found(&[("Cargo.toml", "")], &own),
            ["make test", "cargo clippy --workspace --all-targets"]
        );
    }
}
