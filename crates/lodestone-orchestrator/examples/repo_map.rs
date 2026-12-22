//! Prints the map that a task would get. Only reads. For example:
//! `cargo run -p lodestone-orchestrator --example repo_map -- /path/to/project "src/billing/**"`

use std::path::Path;

use lodestone_context::map::draw;
use lodestone_domain::scope::Scope;
use lodestone_domain::tokens::estimate_tokens;
use lodestone_git::Git;
use lodestone_orchestrator::context::look_at_files;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = args.next().ok_or("Give the folder of a project.")?;
    let scope: Vec<String> = args.collect();
    let scope = Scope::new(&scope)?;
    let started = std::time::Instant::now();
    let files = look_at_files(&Git, Path::new(&root), "HEAD", &[], &scope).await?;
    let map = draw(&files.entries, files.all, 2_000);
    println!("{}", map.text);
    println!(
        "{} of {} files, about {} tokens, in {} ms",
        map.files,
        files.all,
        estimate_tokens(&map.text),
        started.elapsed().as_millis()
    );
    Ok(())
}
