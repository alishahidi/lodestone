//! `lodestone-hook`: called by Claude Code before a session changes a file, runs a command or ends.
//! It reads the call as JSON on stdin and the session's rules from the file it is given.
//!
//! When it cannot answer, it ends with code 2: only that keeps Claude Code from going ahead.

use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

use lodestone_guard::{answer, Rules};

fn run() -> Result<Option<String>, String> {
    let file = std::env::args_os().nth(1).ok_or("Its rules are missing.")?;
    let rules = Rules::load(Path::new(&file)).map_err(|e| format!("Its rules: {e}"))?;
    let mut input = String::new();
    let read = std::io::stdin().read_to_string(&mut input);
    read.map_err(|e| e.to_string())?;
    Ok(answer(&input, &rules)?.map(|answer| answer.to_string()))
}

fn main() -> ExitCode {
    let why = match std::panic::catch_unwind(run) {
        Ok(Ok(answer)) => {
            if let Some(answer) = answer {
                println!("{answer}");
            }
            return ExitCode::SUCCESS;
        }
        Ok(Err(why)) => why,
        Err(_) => "It broke down.".to_owned(),
    };
    eprintln!("Lodestone's guard cannot check this, so it does not go ahead. {why}");
    ExitCode::from(2)
}
