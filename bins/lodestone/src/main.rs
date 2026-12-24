//! `lodestone open BIL-32`: goes on with a task by hand, in its folder and with its session, under the same guard. It
//! works while Lodestone's window is open, and without it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lodestone_git::Git;
use lodestone_orchestrator::by_hand::open;
use lodestone_orchestrator::guard::Programs;
use lodestone_runner::discovery::find_claude;
use lodestone_store::{Store, DB_FILE_NAME};

const HELP: &str = "lodestone open TASK [--new] [--data FOLDER]\n\n\
    Goes on with a task by hand, for example `lodestone open BIL-32`. Lodestone does nothing there until\n\
    you give the task back in its window.\n\n\
    --new           begins a new session instead of going on with the last one\n\
    --data FOLDER   where Lodestone keeps its database, when that is another folder";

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

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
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
