//! Places in a home folder that hold keys, passwords and logins. No task needs them, and a text that a session reads
//! somewhere could ask for them. So they stay closed also with full autonomy.
//!
//! It is a guard, not a wall: a program of the project can read them without naming them here.

use std::path::{Path, PathBuf};

use crate::bash::{named, resolve, Verdict};
use crate::files::real;
use crate::shell::Call;
use crate::Rules;

/// Below the home folder. All that is in a folder counts too.
const PRIVATE: [&str; 33] = [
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
    PRIVATE.into_iter().find(|p| inside.starts_with(p))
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
    place(&path, rules).map_or(Verdict::Fine, refused)
}

/// Judges the files that a command names, whatever it does with them.
pub(crate) fn judge_named(call: &Call, folder: Option<&Path>, rules: &Rules) -> Verdict {
    let words = call
        .words
        .iter()
        .skip(1)
        .chain(&call.reads)
        .chain(&call.writes);
    for word in words {
        if let Some(found) = named(word, folder)
            .iter()
            .find_map(|(_, path)| place(path, rules))
        {
            return refused(found);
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
            "cp ~/.claude/.credentials.json .",
        ] {
            assert!(matches!(judge(bad), Verdict::Refused(_)), "{bad}");
        }
        for fine in [
            "cat .npmrc",
            "cat src/.ssh/readme",
            "ls ~",
            "cat ~/.gitconfig",
            "ls ~/.cargo/registry",
            "echo a=b@c:d",
            "npm install",
        ] {
            assert_eq!(judge(fine), Verdict::Fine, "{fine}");
        }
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
