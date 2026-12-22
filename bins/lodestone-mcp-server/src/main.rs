//! `lodestone-mcp-server`: started by Claude Code for each session that works on a task. Gives it
//! Lodestone's tools on stdio. Its arguments are the database and the id of the task.

use std::path::Path;
use std::process::ExitCode;

use lodestone_mcp::{serve, Tools};
use lodestone_store::Store;

async fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let db = args.next().ok_or("The database is missing.")?;
    let task = args.next().ok_or("The task is missing.")?;
    let store = Store::open_existing(Path::new(&db));
    let store = store.await.map_err(|e| e.to_string())?;
    let tools = Tools::new(store, task.to_string_lossy());
    let served = serve(tokio::io::stdin(), tokio::io::stdout(), tools).await;
    served.map_err(|e| e.to_string())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("Lodestone's tools do not work: {why}");
            ExitCode::FAILURE
        }
    }
}
