//! Starts the user's own programs in a folder: their editor, their terminal, their file manager.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// What a folder is opened in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum OpenWith {
    /// The editor.
    Editor,
    /// A terminal.
    Terminal,
    /// The file manager.
    Files,
}

/// The user's commands. An empty one means that Lodestone looks for a program itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct OpenCommands {
    /// For the editor, such as `code` or `zed --new {}`. `{}` stands for the folder; without it, the folder comes last.
    pub editor: String,
    /// For the terminal, such as `kitty`. It starts in the folder.
    pub terminal: String,
    /// For the file manager.
    pub files: String,
}

const EDITORS: [&str; 9] = [
    "code", "codium", "cursor", "zed", "zeditor", "subl", "idea", "kate", "gedit",
];
const TERMINALS: [&str; 11] = [
    "x-terminal-emulator",
    "gnome-terminal",
    "ptyxis",
    "kgx",
    "konsole",
    "xfce4-terminal",
    "kitty",
    "alacritty",
    "ghostty",
    "foot",
    "xterm",
];
const MANAGERS: [&str; 3] = ["xdg-open", "nautilus", "dolphin"];

impl OpenWith {
    fn names(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Editor => ("editor", &EDITORS),
            Self::Terminal => ("terminal", &TERMINALS),
            Self::Files => ("file manager", &MANAGERS),
        }
    }

    fn own(self, commands: &OpenCommands) -> &str {
        match self {
            Self::Editor => commands.editor.trim(),
            Self::Terminal => commands.terminal.trim(),
            Self::Files => commands.files.trim(),
        }
    }
}

/// The words of a command. Quotes keep words together. No shell reads it, so nothing else means anything.
fn words(line: &str) -> Vec<String> {
    let (mut all, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => all.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    all
}

/// Finds a program on `PATH`, or where its path says.
fn find(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// What stands before a command that a terminal is to run.
fn before_command(terminal: &str) -> &'static [&'static str] {
    match terminal {
        "gnome-terminal" | "ptyxis" | "kgx" => &["--"],
        "xfce4-terminal" => &["-x"],
        "kitty" | "foot" => &[],
        "wezterm" => &["start", "--"],
        _ => &["-e"],
    }
}

/// The program and its arguments. In a terminal it runs `inside`, when there is one.
fn command_for(
    what: OpenWith,
    commands: &OpenCommands,
    folder: &Path,
    inside: &[OsString],
) -> Result<(PathBuf, Vec<OsString>), String> {
    let (name, known) = what.names();
    let mut own = words(what.own(commands)).into_iter();
    let program = match own.next() {
        Some(program) => find(&program).ok_or_else(|| {
            format!("Your {name} `{program}` is not found. Change it in the settings.")
        })?,
        None => {
            let first = known.iter().find_map(|k| find(k));
            first.ok_or_else(|| format!("No {name} is found. Name yours in the settings."))?
        }
    };
    let (mut args, mut has_place) = (Vec::new(), false);
    for word in own {
        has_place |= word.contains("{}");
        args.push(word.replace("{}", &folder.to_string_lossy()).into());
    }
    if what == OpenWith::Terminal {
        if !inside.is_empty() {
            let stem = program.file_name().unwrap_or_default().to_string_lossy();
            args.extend(before_command(&stem).iter().map(Into::into));
            args.extend(inside.iter().cloned());
        }
    } else if !has_place {
        args.push(folder.into());
    }
    Ok((program, args))
}

/// How an editor is told a line: `code --goto file:12`, `zed file:12`, `idea --line 12 file`.
fn at_line(editor: &str, file: &Path, line: u32) -> Vec<OsString> {
    let place = || {
        let mut place = file.as_os_str().to_owned();
        place.push(format!(":{line}"));
        place
    };
    match editor {
        "code" | "codium" | "cursor" | "code-insiders" => vec!["--goto".into(), place()],
        "zed" | "zeditor" | "subl" => vec![place()],
        "idea" | "kate" => vec!["--line".into(), line.to_string().into(), file.into()],
        "gedit" => vec![format!("+{line}").into(), file.into()],
        _ => vec![file.into()],
    }
}

/// Opens one file of a project in the editor, with the folder of the project.
pub fn open_file(
    commands: &OpenCommands,
    root: &Path,
    file: &Path,
    line: Option<u32>,
) -> Result<(), String> {
    let (program, mut args) = command_for(OpenWith::Editor, commands, root, &[])?;
    let stem = program.file_name().unwrap_or_default().to_string_lossy();
    args.extend(at_line(&stem, file, line.unwrap_or(1)));
    let mut command = Command::new(&program);
    command.args(args).current_dir(root);
    start(command)
}

/// Opens a folder. The program goes on when Lodestone closes.
pub fn open(
    what: OpenWith,
    commands: &OpenCommands,
    folder: &Path,
    inside: &[OsString],
) -> Result<(), String> {
    if !folder.is_dir() {
        return Err(format!("The folder {} is not there.", folder.display()));
    }
    let (program, args) = command_for(what, commands, folder, inside)?;
    let mut command = Command::new(&program);
    command.args(args).current_dir(folder);
    start(command)
}

/// The address of a web page, and nothing else: another program or a file must never open from a text that Claude wrote.
fn is_page(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let is_plain = |c: char| !c.is_whitespace() && !c.is_control();
    url.len() <= 2_000 && rest.is_some_and(|r| !r.is_empty() && r.chars().all(is_plain))
}

/// Opens a web page in the user's browser.
pub fn open_page(url: &str) -> Result<(), String> {
    if !is_page(url) {
        return Err("Only the address of a web page can be opened.".to_owned());
    }
    let program = find("xdg-open").ok_or("No program that opens web pages is found (xdg-open).")?;
    let mut command = Command::new(program);
    command.arg(url);
    start(command)
}

/// Starts a program that goes on when Lodestone closes.
fn start(mut command: Command) -> Result<(), String> {
    lodestone_env::as_the_user_has_it(&mut command);
    let name = command.get_program().to_string_lossy().into_owned();
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let started = command.spawn();
    let mut child = started.map_err(|e| format!("{name} did not start: {e}"))?;
    // Somebody has to take note of its end.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_address_of_a_web_page_is_opened() {
        assert!(is_page("https://example.com/a?b=c#d") && is_page("http://localhost:5173"));
        for bad in [
            "file:///etc/passwd",
            "https://",
            "javascript:alert(1)",
            "-x",
            "https://a b",
            "HTTPS",
        ] {
            assert!(!is_page(bad), "{bad}");
        }
    }

    #[test]
    fn an_editor_opens_a_file_at_its_line() {
        let file = Path::new("/data/web/a b.rs");
        assert_eq!(at_line("code", file, 7), ["--goto", "/data/web/a b.rs:7"]);
        assert_eq!(
            at_line("kate", file, 7),
            ["--line", "7", "/data/web/a b.rs"]
        );
        // Of an unknown one nobody knows how it is told a line.
        assert_eq!(at_line("nano", file, 7), ["/data/web/a b.rs"]);
    }

    #[test]
    fn the_command_of_the_user_gets_the_folder() {
        let folder = Path::new("/data/My task");
        let commands = OpenCommands {
            editor: "sh -c 'a b' --at={}".into(),
            terminal: "/bin/sh --big".into(),
            files: "sh".into(),
        };
        let args =
            |what, inside: &[OsString]| command_for(what, &commands, folder, inside).unwrap().1;
        assert_eq!(
            args(OpenWith::Editor, &[]),
            ["-c", "a b", "--at=/data/My task"]
        );
        assert_eq!(args(OpenWith::Files, &[]), ["/data/My task"]);
        assert_eq!(args(OpenWith::Terminal, &[]), ["--big"]);
        let inside = ["lodestone".into(), "open".into()];
        assert_eq!(
            args(OpenWith::Terminal, &inside),
            ["--big", "-e", "lodestone", "open"]
        );
        let none = OpenCommands {
            editor: "no-such-editor".into(),
            ..commands.clone()
        };
        let why = command_for(OpenWith::Editor, &none, folder, &[]).unwrap_err();
        assert!(why.contains("no-such-editor"), "{why}");
    }
}
