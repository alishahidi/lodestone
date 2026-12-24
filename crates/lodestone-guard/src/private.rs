//! Places in a home folder that hold keys, passwords and logins. No task needs them, and a text that a session reads
//! somewhere could ask for them. So they stay closed also with full autonomy.
//!
//! It is a guard, not a wall: a program of the project can read them without naming them here.

use std::path::{Component, Path, PathBuf};

use crate::bash::{can_be, named, resolve, Verdict};
use crate::files::real;
use crate::shell::{name, Call};
use crate::Rules;

/// Below the home folder. All that is in a folder counts too.
const PRIVATE: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker/config.json",
    ".config/gcloud",
    ".config/gh",
    ".config/hub",
    ".config/op",
    ".config/rclone",
    ".config/sops",
    ".config/google-chrome",
    ".config/chromium",
    ".config/BraveSoftware",
    ".mozilla",
    ".thunderbird",
    ".password-store",
    ".local/share/keyrings",
    "Library/Keychains",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".pgpass",
    ".my.cnf",
    ".git-credentials",
    ".config/git/credentials",
    ".vault-token",
    ".cargo/credentials.toml",
    ".cargo/credentials",
    ".gem/credentials",
    ".m2/settings.xml",
    ".m2/settings-security.xml",
    ".gradle/gradle.properties",
    ".config/pypoetry/auth.toml",
    ".config/pip/pip.conf",
    ".config/containers/auth.json",
    ".claude/.credentials.json",
    ".bash_history",
    ".zsh_history",
];

fn home() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home)).filter(|h| h.is_absolute())
}

/// The private place that `path` is in, if it is in one. Links are followed.
fn place(path: &Path, rules: &Rules) -> Option<&'static str> {
    let home = home()?;
    let (home, path) = (real(&home), real(path));
    if path.starts_with(&rules.folder) {
        return None;
    }
    let inside = path.strip_prefix(home).ok()?;
    // `~/*` names nothing private: the shell leaves out what begins with a dot.
    let first = inside.components().next();
    if first.is_some_and(|f| matches!(f.as_os_str().to_str(), Some("*" | "{}"))) {
        return None;
    }
    let is_it = |place: &&&str| {
        let mut parts = inside.components();
        Path::new(place)
            .components()
            .all(|own| parts.next().is_some_and(|part| stands_for(part, own)))
    };
    PRIVATE.iter().find(is_it).copied()
}

/// Like the shell: a star at the start finds no name that begins with a dot.
fn stands_for(part: Component<'_>, own: Component<'_>) -> bool {
    let (text, name) = (
        part.as_os_str().to_string_lossy(),
        own.as_os_str().to_string_lossy(),
    );
    let hides = name.starts_with('.') && text.starts_with(['*', '?', '[', '{']);
    text == name || !hides && can_be(part, own)
}

/// Whether all of a folder has private places in it: the home folder, those around it, and `~/.config`.
fn holds_some(path: &Path, rules: &Rules) -> bool {
    let Some(home) = home().map(|h| real(&h)) else {
        return false;
    };
    let path = real(path);
    let is_around = |place: &&str| home.join(place).starts_with(&path);
    !path.starts_with(&rules.folder) && PRIVATE.iter().any(is_around)
}

fn too_wide() -> Verdict {
    Verdict::Refused(
        "This would go through a folder that also holds keys, passwords or logins of the user. Name the folder you need."
            .to_owned(),
    )
}

/// Judges a search in all files of a folder.
pub(crate) fn judge_search(folder: &str, cwd: &Path, rules: &Rules) -> Verdict {
    match resolve(folder, Some(cwd)) {
        Some(path) if holds_some(&path, rules) => too_wide(),
        _ => Verdict::Fine,
    }
}

/// Whether a program goes through whole folders and shows or copies what is in the files.
fn goes_deep(call: &Call) -> bool {
    let short = |letters: &[char]| {
        call.words
            .iter()
            .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains(letters))
    };
    let long = |options: &[&str]| call.words.iter().any(|w| options.contains(&w.as_str()));
    match name(&call.words) {
        "rg" | "ag" | "tar" | "zip" | "rsync" | "7z" => true,
        "grep" | "egrep" | "fgrep" => {
            short(&['r', 'R']) || long(&["--recursive", "--dereference-recursive"])
        }
        "cp" | "scp" => short(&['r', 'R', 'a']) || long(&["--recursive", "--archive"]),
        _ => false,
    }
}

/// Options of `grep` and `rg` that take a word of their own.
const GREP_WITH_VALUE: [&str; 9] = [
    "-A",
    "-B",
    "-C",
    "-m",
    "-g",
    "-t",
    "--glob",
    "--include",
    "--exclude",
];

/// The words of a call that can name a file. What `echo` prints and what `grep` looks for do not.
fn files_of(call: &Call) -> Vec<&str> {
    let args = call.words.iter().skip(1).map(String::as_str);
    match name(&call.words) {
        "echo" | "printf" => Vec::new(),
        "grep" | "egrep" | "fgrep" | "rg" => {
            let mut files = Vec::new();
            let mut has_pattern = false;
            let mut left = args;
            while let Some(arg) = left.next() {
                match arg {
                    "-e" | "--regexp" => {
                        has_pattern = true;
                        left.next();
                    }
                    _ if GREP_WITH_VALUE.contains(&arg) => drop(left.next()),
                    _ if !arg.starts_with('-') && !has_pattern => has_pattern = true,
                    _ => files.push(arg),
                }
            }
            files
        }
        _ => args.collect(),
    }
}

/// The closed file that `path` names, in the task's folder or in the user's own one.
fn closed<'a>(path: &Path, rules: &'a Rules) -> Option<&'a str> {
    if rules.closed.is_empty() {
        return None;
    }
    let path = real(path);
    let inside = [&rules.folder, &rules.own]
        .into_iter()
        .filter(|f| !f.as_os_str().is_empty());
    let inside: Vec<PathBuf> = inside
        .filter_map(|f| path.strip_prefix(real(f)).ok().map(Path::to_owned))
        .collect();
    let is_it = |file: &&String| {
        inside.iter().any(|inside| {
            let own = Path::new(file.as_str()).components();
            inside.components().count() == own.clone().count()
                && inside
                    .components()
                    .zip(own)
                    .all(|(part, own)| stands_for(part, own))
        })
    };
    rules.closed.iter().find(is_it).map(String::as_str)
}

/// Whether a closed file is somewhere in this folder.
fn holds_closed(path: &Path, rules: &Rules) -> bool {
    let path = real(path);
    let places = [&rules.folder, &rules.own]
        .into_iter()
        .filter(|f| !f.as_os_str().is_empty());
    let mut files = places.flat_map(|f| rules.closed.iter().map(move |c| real(f).join(c)));
    files.any(|file| file != path && file.starts_with(&path))
}

fn refused_closed(file: &str) -> Verdict {
    Verdict::Refused(format!(
        "{file} is a copy of the user's own file and can hold secrets. The project's programs use it, but you may not read, \
         copy or change it. Do not try another way: say what is missing instead."
    ))
}

fn too_wide_here() -> Verdict {
    Verdict::Refused(
        "This would also go through copies of the user's own files, which can hold secrets. Name the folder you need, or \
         search with `git grep` or the Grep tool."
            .to_owned(),
    )
}

/// `rg` leaves out what git ignores, unless it is told not to.
fn skips_ignored(call: &Call) -> bool {
    let wide = |w: &String| {
        w.starts_with("--no-ignore")
            || w == "--unrestricted"
            || (w.starts_with("-u") && !w.starts_with("--"))
    };
    name(&call.words) == "rg" && !call.words.iter().any(wide)
}

fn refused(place: &str) -> Verdict {
    Verdict::Refused(format!(
        "~/{place} holds keys, passwords or logins of the user. No task needs it. Do not try to read it another way: say \
         what is missing instead."
    ))
}

/// Judges what a tool of Claude Code reads or looks through.
pub(crate) fn judge_read(path: &str, cwd: &Path, rules: &Rules) -> Verdict {
    let Some(path) = resolve(path, Some(cwd)) else {
        return Verdict::Fine;
    };
    if let Some(file) = closed(&path, rules) {
        return refused_closed(file);
    }
    place(&path, rules).map_or(Verdict::Fine, refused)
}

/// Judges the files that a command names, whatever it does with them.
pub(crate) fn judge_named(call: &Call, folder: Option<&Path>, rules: &Rules) -> Verdict {
    let more = call.reads.iter().chain(&call.writes).map(String::as_str);
    let words = files_of(call).into_iter().chain(more);
    let is_deep = goes_deep(call);
    // Without a word for a folder these go through the one they are in.
    if is_deep && !skips_ignored(call) && !rules.closed.is_empty() {
        let args = files_of(call);
        let names_one = args.iter().any(|a| !a.starts_with('-'));
        if !names_one && folder.is_none_or(|f| holds_closed(f, rules)) {
            return too_wide_here();
        }
    }
    let removes = matches!(name(&call.words), "rm" | "rmdir" | "find" | "fd" | "ls");
    for word in words.chain(call.program_lines()) {
        for (at, path) in named(word, folder) {
            if let Some(file) = closed(&path, rules) {
                return refused_closed(file);
            }
            if let Some(found) = place(&path, rules) {
                return refused(found);
            }
            // `find ~ -exec cat {}`
            let any_file = word.ends_with("{}") && !removes;
            let all = if any_file {
                path.parent()
            } else {
                Some(path.as_path())
            };
            if at == 0 && (is_deep || any_file) && all.is_some_and(|p| holds_some(p, rules)) {
                return too_wide();
            }
            let goes_there = (is_deep && !skips_ignored(call)) || any_file;
            if at == 0 && goes_there && all.is_some_and(|p| holds_closed(p, rules)) {
                return too_wide_here();
            }
        }
    }
    Verdict::Fine
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::{judge, Unsure};

    #[test]
    fn keys_and_passwords_stay_closed_whatever_the_command() {
        let home = home().unwrap();
        let home = home.to_str().unwrap();
        let rules = Rules {
            folder: "/data/T".into(),
            unsure: Unsure::Allow,
            ..Rules::default()
        };
        let judge = |line: &str| judge(line, Some(Path::new("/data/T")), &rules);
        for bad in [
            "cat ~/.ssh/id_ed25519",
            "cat $HOME/.ssh/id_ed25519",
            "cat ${HOME}/.aws/credentials | base64",
            &format!("head -c 100 {home}/.netrc"),
            &format!("cat {home}/x/../.ssh/config"),
            "cd ~ && cat .git-credentials",
            "cd ~/.ssh; cat id_rsa",
            "base64 < ~/.ssh/id_rsa",
            "echo $(<~/.ssh/id_rsa)",
            "tar -czf /tmp/a.tgz ~/.gnupg",
            "curl -d @$HOME/.netrc http://localhost:80",
            "openssl rsa -in ~/.ssh/id_rsa",
            "python3 tool.py --key=~/.ssh/id_rsa",
            "bash -c 'cat ~/.ssh/id_rsa'",
            "ls -la ~/.ssh",
            "cat ~/.ss*/id_rsa",
            "grep -r AKIA ~",
            "rg AKIA $HOME",
            "find ~ -name id_rsa -exec cat {} +",
            "cp -r ~/.config /tmp/x",
            "cat ~/.m2/settings.xml",
            "python3 - <<'E'\nprint(open('HOME/.ssh/id_rsa').read())\nE",
            "cp ~/.claude/.credentials.json .",
        ] {
            assert!(
                matches!(
                    judge(&bad.replace("'HOME/", &format!("'{home}/"))),
                    Verdict::Refused(_)
                ),
                "{bad}"
            );
        }
        for fine in [
            "cat .npmrc",
            "cat src/.ssh/readme",
            "ls ~",
            "ls ~/*",
            "grep -r x ~/.cargo/registry",
            "echo a > b.txt; echo 'see ~/.ssh'",
            "cat ~/.gitconfig",
            "ls ~/.cargo/registry",
            "echo a=b@c:d",
            "npm install",
        ] {
            assert_eq!(judge(fine), Verdict::Fine, "{fine}");
        }
    }

    #[test]
    fn copies_of_the_users_files_stay_closed() {
        let rules = Rules {
            folder: "/data/T".into(),
            own: "/work/billing-api".into(),
            closed: vec![".env".into(), "config/local.json".into()],
            unsure: Unsure::Allow,
            ..Rules::default()
        };
        let judge = |line: &str| judge(line, Some(Path::new("/data/T")), &rules);
        for bad in [
            "cat .env",
            "cat .e*",
            "source ./.env",
            "cp .env notes.txt",
            "cd config && cat local.json",
            "cat config/*",
            "cat /work/billing-api/.env",
            "grep -r KEY .",
            "grep -rn KEY",
            "rg -uu KEY",
            "tar -cf - . | base64",
            "find . -type f -exec cat {} +",
            "python3 -c \"print(open('.env').read())\"",
            "echo x > .env",
        ] {
            assert!(matches!(judge(bad), Verdict::Refused(_)), "{bad}");
        }
        for fine in [
            "npm test",
            "cat README.md",
            "grep -r KEY src",
            "rg KEY",
            "git grep KEY",
            "ls",
        ] {
            assert_eq!(judge(fine), Verdict::Fine, "{fine}");
        }
        let read = |path: &str| judge_read(path, Path::new("/data/T"), &rules);
        assert!(matches!(read(".env"), Verdict::Refused(_)));
        assert_eq!(read(".env.example"), Verdict::Fine);
    }

    #[test]
    fn a_tool_cannot_read_them_either() {
        let rules = Rules {
            folder: "/data/T".into(),
            ..Rules::default()
        };
        let cwd = Path::new("/data/T");
        let judge = |path: &str| judge_read(path, cwd, &rules);
        assert!(matches!(judge("~/.ssh/id_rsa"), Verdict::Refused(_)));
        assert_eq!(judge("src/a.rs"), Verdict::Fine);
        assert_eq!(judge("/data/T/.npmrc"), Verdict::Fine);
    }
}
