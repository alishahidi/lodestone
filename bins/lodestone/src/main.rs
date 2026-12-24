//! `lodestone open BIL-32`: goes on with a task by hand, in its folder and with its session, under the same guard. It
//! works while Lodestone's window is open, and without it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lodestone_git::Git;
use lodestone_orchestrator::by_hand::{new_session_id, open};
use lodestone_orchestrator::guard::Programs;
use lodestone_orchestrator::own::{report, OwnSession, Used};
use lodestone_orchestrator::proof::Proof;
use lodestone_runner::discovery::find_claude;
use lodestone_runner::AS_TODAY;
use lodestone_store::{now_ms, Store, DB_FILE_NAME};

const HELP: &str = "lodestone open TASK [--new] [--data FOLDER]\n\n\
    Goes on with a task by hand, for example `lodestone open BIL-32`. Lodestone does nothing there until\n\
    you give the task back in its window.\n\n\
    --new           begins a new session instead of going on with the last one\n\
    --data FOLDER   where Lodestone keeps its database, when that is another folder\n\n\
    lodestone claude [--guard] [WHAT CLAUDE CODE TAKES]\n\n\
    Starts Claude Code here as you know it. The session stands on Live while it runs, with its tokens.\n\n\
    --guard         Lodestone's guard is asked too: no commit, no push, nothing outside this project";

/// The folder in which Lodestone's window keeps its data.
fn data_dir() -> Option<PathBuf> {
    let given = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = || std::env::home_dir().map(|h| h.join(".local/share"));
    let base = given.filter(|p| p.is_absolute()).or_else(home)?;
    Some(base.join("dev.lodestone.app"))
}

struct Wish {
    task: String,
    afresh: bool,
    data: PathBuf,
    /// Keeps the terminal open after an error, so that it can be read.
    hold: bool,
}

fn wish() -> Result<Option<Wish>, String> {
    let (mut words, mut afresh, mut data, mut hold) = (Vec::new(), false, None, false);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--new" => afresh = true,
            "--hold" => hold = true,
            // Git and the session work in other folders, so it must be a whole path.
            "--data" => {
                let folder = args.next().ok_or("Name the folder after --data.")?;
                data = Some(std::path::absolute(folder).map_err(|e| e.to_string())?);
            }
            _ => words.push(arg),
        }
    }
    let [what, task] = words.as_slice() else {
        return Ok(None);
    };
    if what != "open" {
        return Err(format!("There is no command {what}.\n\n{HELP}"));
    }
    let data = data
        .or_else(data_dir)
        .ok_or("Your home folder is not known.")?;
    Ok(Some(Wish {
        task: task.clone(),
        afresh,
        data,
        hold,
    }))
}

async fn go_on(wish: &Wish) -> Result<ExitCode, String> {
    let db: &Path = &wish.data.join(DB_FILE_NAME);
    if !db.is_file() {
        return Err(format!("Lodestone has no data in {}.", wish.data.display()));
    }
    let store = Store::open_existing(db).await.map_err(|e| e.to_string())?;
    let chosen = store.get_setting::<PathBuf>("claude_path").await;
    let chosen = chosen.map_err(|e| e.to_string())?;
    let claude = find_claude(chosen.as_deref().filter(|p| !p.as_os_str().is_empty()));
    let claude = claude.ok_or("Claude Code is not found. Set its path in Lodestone's settings.")?;
    let programs = Programs::find()?;
    // It can be another version than the one that Lodestone saw.
    let guarded = Proof::default().require(&claude, &programs).await;
    guarded.map_err(|e| e.to_string())?;
    let opened = open(
        &store,
        &Git,
        &wish.data,
        &programs,
        &claude,
        &wish.task,
        wish.afresh,
    );
    let mut opened = opened.await.map_err(|e| e.to_string())?;
    let key = opened.task.key.clone();
    println!("{key} is with you, in {}", opened.folder.display());
    let started = opened.command.spawn();
    let mut session = started.map_err(|e| {
        format!("Claude Code did not start: {e}\n{key} is with you. Give it back in Lodestone's window.")
    })?;
    if let Err(e) = opened.runs(&store, session.id()).await {
        eprintln!("Lodestone could not note this session: {e}");
    }
    // Nothing else happens meanwhile, so it may block.
    let ended = session.wait().map_err(|e| e.to_string())?;
    if let Err(e) = opened.ended(&store).await {
        eprintln!("Lodestone could not note that this session ended: {e}");
    }
    println!(
        "\n{key} is still with you. Give it back in Lodestone's window, and its work is checked."
    );
    println!("To go on with it: lodestone open {key}");
    Ok(match ended.success() {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    })
}

/// Words after `claude` that are no session but a command of its own.
const NO_SESSION: [&str; 14] = [
    "agents",
    "auth",
    "auto-mode",
    "config",
    "doctor",
    "gateway",
    "install",
    "mcp",
    "plugin",
    "plugins",
    "project",
    "setup-token",
    "update",
    "upgrade",
];

/// What takes a session away from the guard: it turns hooks off, gives other settings, or works somewhere else.
const NOT_WITH_GUARD: [&str; 15] = [
    "--settings",
    "--managed-settings",
    "--bare",
    "--safe-mode",
    "--cloud",
    "--remote",
    "--remote-control",
    "--teleport",
    "--desktop",
    "--bg",
    "--background",
    "--worktree",
    "-w",
    "--tmux",
    "--environment",
];

/// The first of the user's words with which the guard would not be asked.
fn against_guard(args: &[String]) -> Option<&str> {
    let is_one = |a: &str| {
        let name = a.split('=').next().unwrap_or(a);
        NOT_WITH_GUARD.contains(&name) || a.starts_with("--settings")
    };
    let first = args.first().map(String::as_str);
    let command = first.filter(|a| NO_SESSION.contains(a));
    command.or_else(|| args.iter().map(String::as_str).find(|a| is_one(a)))
}

/// The id that a session of the user will have, when that can be known. `None` in the first place when none starts; the
/// second says whether Claude Code has to be told the id.
fn session_of(args: &[String]) -> (Option<String>, bool) {
    let takes = |names: &[&str]| args.iter().position(|a| names.contains(&a.as_str()));
    if let Some(at) = takes(&["--session-id"]) {
        return (args.get(at + 1).cloned(), false);
    }
    if let Some(at) = takes(&["--resume", "-r"]) {
        let given = args
            .get(at + 1)
            .filter(|id| id.len() == 36 && !id.contains(char::is_whitespace));
        let forks = takes(&["--fork-session"]).is_some();
        return (given.filter(|_| !forks).cloned(), false);
    }
    if takes(&["--continue", "-c", "--from-pr"]).is_some()
        || args.iter().any(|a| a.contains("--resume="))
    {
        return (None, false);
    }
    (Some(new_session_id()), true)
}

/// Starts Claude Code as the user would, and tells Lodestone's window that it runs.
async fn own_session(data: &Path, guarded: bool, args: &[String]) -> Result<ExitCode, String> {
    if let Some(word) = against_guard(args).filter(|_| guarded) {
        return Err(format!(
            "Lodestone's guard would not be asked with {word}. Leave out {word}, or leave out --guard."
        ));
    }
    // Without a window there is nothing to tell, and Claude Code still starts.
    let store = Store::open_existing(&data.join(DB_FILE_NAME)).await.ok();
    let chosen = match &store {
        Some(store) => store
            .get_setting::<PathBuf>("claude_path")
            .await
            .ok()
            .flatten(),
        None => None,
    };
    let claude = find_claude(chosen.as_deref().filter(|p| !p.as_os_str().is_empty()));
    let claude = claude.ok_or("Claude Code is not found. Set its path in Lodestone's settings.")?;
    let mut command = std::process::Command::new(&claude);
    command.args(args);
    let is_command = args
        .first()
        .is_some_and(|a| NO_SESSION.contains(&a.as_str()));
    let is_question = args
        .iter()
        .any(|a| matches!(a.as_str(), "--help" | "-h" | "--version" | "-v"));
    if is_command || is_question {
        let ended = command.status().map_err(|e| e.to_string())?;
        return Ok(if ended.success() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let folder = std::env::current_dir().map_err(|e| e.to_string())?;
    let (known, is_new) = session_of(args);
    let id = known.clone().unwrap_or_else(new_session_id);
    if is_new {
        command.args(["--session-id", &id]);
    }
    let mut rules = None;
    if guarded {
        let programs = Programs::find()?;
        Proof::default()
            .require(&claude, &programs)
            .await
            .map_err(|e| e.to_string())?;
        let root = folder.ancestors().find(|f| f.join(".git").exists());
        let root = root.ok_or("The guard needs a git project. Start this in the folder of one.")?;
        let mut project = None;
        // A project can be a folder inside the repository.
        for place in folder.ancestors().take_while(|p| p.starts_with(root)) {
            if let (Some(store), None) = (&store, &project) {
                project = store.project_in(place).await.map_err(|e| e.to_string())?;
            }
        }
        if project.is_none() {
            eprintln!(
                "This folder is no project in Lodestone. The guard is asked, but it knows no blocked commands and no closed \
                 files of yours."
            );
        }
        // Its file must not have a name that somebody else chose.
        let name = new_session_id();
        let own = programs.guard_own(root, project.as_ref(), data, &name);
        let (settings, path) = own.map_err(|e| e.to_string())?;
        command.args(["--settings", &settings]).envs(AS_TODAY);
        rules = Some(path);
    }
    let config = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let config = config.or_else(|| std::env::home_dir().map(|h| h.join(".claude")));
    let used = known
        .as_deref()
        .zip(config)
        .map(|(id, config)| Used::new(&config, id));
    let session = OwnSession {
        id,
        folder: folder.display().to_string(),
        guarded,
        started_at: now_ms(),
        tokens: None,
    };
    let started = command.spawn();
    let clean = |rules: Option<PathBuf>| rules.map(std::fs::remove_file);
    let mut child = match started {
        Ok(child) => child,
        Err(e) => {
            clean(rules);
            return Err(format!("Claude Code did not start: {e}"));
        }
    };
    let ended = tokio::task::spawn_blocking(move || child.wait());
    let ended = tokio::select! {
        ended = ended => ended,
        () = report(data, session, used) => return Err("The report ended.".to_owned()),
    };
    clean(rules);
    let ended = ended
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(if ended.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The data folder, whether the guard is asked, and what Claude Code gets.
type OwnWish = (PathBuf, bool, Vec<String>);

/// The words after `lodestone claude`: whether the guard is wanted, another data folder, and what Claude Code gets.
fn own_wish() -> Option<Result<OwnWish, String>> {
    let mut args = std::env::args().skip(1).peekable();
    args.next_if(|a| a == "claude")?;
    let (mut guarded, mut data) = (false, None);
    loop {
        if args.next_if(|a| a == "--guard").is_some() {
            guarded = true;
        } else if args.next_if(|a| a == "--data").is_some() {
            let Some(folder) = args.next() else {
                return Some(Err("Name the folder after --data.".to_owned()));
            };
            data = std::path::absolute(folder).ok();
        } else {
            break;
        }
    }
    args.next_if(|a| a == "--");
    let data = data
        .or_else(data_dir)
        .ok_or("Your home folder is not known.");
    Some(
        data.map(|d| (d, guarded, args.collect()))
            .map_err(Into::into),
    )
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if let Some(own) = own_wish() {
        let done = match own {
            Ok((data, guarded, args)) => own_session(&data, guarded, &args).await,
            Err(why) => Err(why),
        };
        return done.unwrap_or_else(|why| {
            eprintln!("{why}");
            ExitCode::FAILURE
        });
    }
    let done = match wish() {
        Ok(Some(wish)) => {
            let done = go_on(&wish).await;
            if let (Err(why), true) = (&done, wish.hold) {
                eprintln!("{why}\n\nPress Enter to close this window.");
                let _ = std::io::stdin().read_line(&mut String::new());
                return ExitCode::FAILURE;
            }
            done
        }
        Ok(None) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Err(why) => Err(why),
    };
    done.unwrap_or_else(|why| {
        eprintln!("{why}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_switches_the_guard_off_goes_with_it() {
        let find = |words: &[&str]| {
            let words: Vec<_> = words.iter().map(|w| (*w).to_owned()).collect();
            against_guard(&words).map(str::to_owned)
        };
        for word in [
            "--safe-mode",
            "--bare",
            "--settings=x",
            "--cloud",
            "--bg",
            "agents",
        ] {
            assert_eq!(find(&[word]).as_deref(), Some(word));
        }
        assert_eq!(find(&["--model", "haiku", "tell me about agents"]), None);
    }
}
