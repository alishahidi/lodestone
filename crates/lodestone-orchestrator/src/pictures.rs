//! Pictures of a project's screens for the design review, from its own dev server and with its own Playwright.
//!
//! Only for a project that the user trusts and where they turned it on. Without pictures the review is made from the
//! code, so nothing here is an error: what is missing is said.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lodestone_context::secrets::mask;
use lodestone_domain::Project;
use lodestone_git::Change;
use lodestone_runner::{run_shell, Attachment, Server};
use serde::Deserialize;

use crate::commands::clean;

/// How long the dev server may take until it says its address.
const START: Duration = Duration::from_secs(180);
/// How long the pictures may take.
const TAKING: Duration = Duration::from_secs(180);
/// How long one picture may take. Tests have less patience.
const PATIENCE: Duration = Duration::from_secs(30);
/// How often is looked whether the server is there.
const LOOK: Duration = Duration::from_millis(150);
/// Most characters of what a server said before it ended.
const MAX_SAID: usize = 1_500;
/// Largest picture that is sent.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

const SCRIPT: &str = include_str!("pictures.mjs");

/// The pictures, and what to say about them.
#[derive(Debug, Default)]
pub(crate) struct Pictures {
    /// The pictures themselves.
    pub taken: Vec<Attachment>,
    /// What they show, or why there are none, for the reviewer.
    pub about: String,
    /// The same in one sentence, for people.
    pub seen: String,
}

impl Pictures {
    fn none(why: &str) -> Self {
        Self {
            taken: Vec::new(),
            about: format!(
                "There are none: {why}. Judge from the code, and do not claim to have seen the screen."
            ),
            seen: format!("From the code, without pictures: {why}."),
        }
    }

    /// Nobody asked for them.
    pub(crate) fn off() -> Self {
        Self {
            seen: "From the code, without pictures.".into(),
            ..Self::none("they are turned off")
        }
    }
}

#[derive(Deserialize)]
struct Answer {
    missing: Option<String>,
    pictures: Vec<Taken>,
    problems: Vec<String>,
}

#[derive(Deserialize)]
struct Taken {
    file: String,
    name: String,
}

/// Starts the dev server in `folder`, where the change is, and takes pictures of the project's pages. The server ends
/// with this, also when the returned future is dropped.
pub(crate) async fn take(
    project: &Project,
    folder: &Path,
    changes: &[Change],
    env: &[(String, String)],
    limit: Duration,
) -> Pictures {
    let settings = &project.settings;
    if !settings.design_screenshots {
        return Pictures::off();
    }
    if project.trusted_at.is_none() {
        return Pictures::none("the project is not trusted yet");
    }
    let command = settings.dev_server.as_deref().unwrap_or_default().trim();
    if command.is_empty() {
        return Pictures::none("the settings have no command for the dev server");
    }
    let mut env: Vec<_> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    // Some dev servers open the person's browser.
    env.push(("BROWSER", "none"));
    let mut server = match Server::start(folder, command, &env) {
        Ok(server) => server,
        Err(e) => return Pictures::none(&format!("{command} could not be started: {e}")),
    };
    let pictures = match address(&mut server, command, folder).await {
        Ok(base) => {
            let patience = PATIENCE.min(limit / 10);
            of_pages(project, folder, changes, &env, &base, patience).await
        }
        Err(why) => Err(why),
    };
    server.stop().await;
    pictures.unwrap_or_else(|why| Pictures::none(&why))
}

/// Waits until the server says where it is.
async fn address(server: &mut Server, command: &str, folder: &Path) -> Result<String, String> {
    let waits = async {
        loop {
            // Asked first: what it printed before it ended is read then.
            let ended = server.has_ended();
            let output = server.output();
            if ended {
                let said = clean(folder, &output);
                let from = said
                    .char_indices()
                    .rev()
                    .nth(MAX_SAID)
                    .map_or(0, |(i, _)| i);
                let said = said[from..].trim();
                return Err(format!(
                    "{command} ended before it was ready. It said: {said}"
                ));
            }
            // One that somebody else has, such as the person's own server, shows other code. Tools also print such an
            // address: that its port is taken, or where an API is.
            let is_its = |(_, port): &(String, u16)| server.owns_port(*port).unwrap_or(true);
            if let Some((address, _)) = addresses_in(&output).into_iter().find(is_its) {
                return Ok(address);
            }
            tokio::time::sleep(LOOK).await;
        }
    };
    tokio::time::timeout(START, waits)
        .await
        .unwrap_or_else(|_| {
            let limit = START.as_secs();
            Err(format!(
                "{command} did not say an address that it answers on itself within {limit} s"
            ))
        })
}

/// The addresses on this computer that a dev server printed, such as `http://localhost:5173`, each with its port. What it
/// calls local comes first. Some print only a port.
fn addresses_in(output: &str) -> Vec<(String, u16)> {
    let plain = without_colours(output);
    let lines = || plain.lines();
    let local = lines().filter(|l| l.to_lowercase().contains("local:"));
    let mut found: Vec<_> = local.chain(lines()).flat_map(urls_in).collect();
    found.extend(lines().filter_map(|line| {
        let line = line.to_lowercase();
        let (_, rest) = line.split_once("port")?;
        let rest = rest.trim_start_matches(|c: char| !c.is_ascii_digit() && c != '.');
        port_in(rest).map(|port| (format!("http://localhost:{port}"), port))
    }));
    found
}

fn urls_in(line: &str) -> Vec<(String, u16)> {
    let starts = line.match_indices("http");
    let found = starts.filter_map(|(at, _)| {
        let whole = &line[at..];
        let (scheme, rest) = whole.split_once("://")?;
        let usual = match scheme {
            "http" => 80,
            "https" => 443,
            _ => return None,
        };
        let hosts = ["localhost", "127.0.0.1", "[::1]", "0.0.0.0", "[::]"];
        let host = hosts.into_iter().find(|h| rest.starts_with(h))?;
        let after = &rest[host.len()..];
        // `0.0.0.0` means every address of this computer, and is none itself.
        let host = match host {
            "0.0.0.0" | "[::]" => "localhost",
            host => host,
        };
        match after.strip_prefix(':') {
            Some(port) => port_in(port).map(|port| (format!("{scheme}://{host}:{port}"), port)),
            None if after.starts_with(['.', '-']) || after.starts_with(char::is_alphanumeric) => {
                None
            }
            None => Some((format!("{scheme}://{host}"), usual)),
        }
    });
    found.collect()
}

fn port_in(text: &str) -> Option<u16> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|port| *port >= 80)
}

/// Without the signs that colour a text in a terminal. They can stand in the middle of an address.
fn without_colours(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            plain.push(c);
        } else if chars.next() == Some('[') {
            // Ends with the first letter.
            chars.by_ref().find(|c| ('@'..='~').contains(c));
        }
    }
    plain
}

/// Where the project's Playwright can be: beside what changed, above that, and the same in the person's own folder,
/// which has the browsers when they are kept inside `node_modules`.
fn places(folder: &Path, root: &Path, changes: &[Change]) -> Vec<PathBuf> {
    let mut inside: Vec<&Path> = Vec::new();
    for change in changes {
        for place in Path::new(&change.path).ancestors().skip(1) {
            if !inside.contains(&place) {
                inside.push(place);
            }
        }
    }
    inside.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    let all = [folder, root].into_iter();
    let all = all.flat_map(|base| inside.iter().map(move |p| base.join(p)));
    all.filter(|p| p.join("package.json").is_file()).collect()
}

async fn of_pages(
    project: &Project,
    folder: &Path,
    changes: &[Change],
    env: &[(&str, &str)],
    base: &str,
    patience: Duration,
) -> Result<Pictures, String> {
    let unusual = |e: std::io::Error| format!("the pictures could not be taken: {e}");
    let out = tempfile::tempdir().map_err(unusual)?;
    let script = out.path().join("pictures.mjs");
    tokio::fs::write(&script, SCRIPT).await.map_err(unusual)?;
    let pages = project.settings.pages();
    let what = serde_json::json!({
        "base": base,
        "pages": pages,
        "folders": places(folder, Path::new(&project.root_path), changes),
        "out": out.path(),
        "patience": u64::try_from(patience.as_millis()).unwrap_or(u64::MAX),
    });
    let what = what.to_string();
    let script = script.to_string_lossy();
    let mut env = env.to_vec();
    env.extend([
        ("LODESTONE_PICTURES", what.as_str()),
        ("LODESTONE_SCRIPT", &script),
    ]);
    let ran = run_shell(folder, "node \"$LODESTONE_SCRIPT\"", &env, TAKING).await;
    let ran = ran.map_err(unusual)?;
    if ran.code == Some(127) {
        return Err("Node is not installed".into());
    }
    let read = tokio::fs::read(out.path().join("result.json")).await;
    let answer = read
        .ok()
        .and_then(|json| serde_json::from_slice::<Answer>(&json).ok());
    let Some(answer) = answer else {
        tracing::warn!(output = %mask(&ran.output), timed_out = ran.timed_out, "no pictures were taken");
        return Err("the pictures could not be taken".into());
    };
    if let Some(missing) = answer.missing {
        return Err(missing);
    }
    let mut taken = Vec::new();
    let mut problems = answer.problems;
    for picture in answer.pictures {
        let file = out.path().join(&picture.file);
        let size = tokio::fs::metadata(&file).await.map_err(unusual)?.len();
        if size > MAX_BYTES {
            problems.push(format!("The picture of {} is too large.", picture.name));
        } else {
            taken.push(Attachment {
                name: picture.name,
                media_type: "image/jpeg".into(),
                bytes: tokio::fs::read(&file).await.map_err(unusual)?,
            });
        }
    }
    let problems = mask(&problems.join("\n"));
    if taken.is_empty() {
        let first = problems.lines().next().unwrap_or("no page could be opened");
        return Err(first.trim_end_matches('.').to_owned());
    }
    let mut about = "They are attached, each with its page and size, and show the running project with the change. \
        They show each page as it opens, before anybody clicks or types: what appears later is not on them. \
        A page can need data or a login that is missing here: that is not a finding."
        .to_owned();
    if !problems.is_empty() {
        about.push_str("\nWhat was noticed while they were taken:\n");
        about.push_str(&problems);
    }
    let seen = format!(
        "Seen in {} of {}.",
        count(taken.len(), "picture"),
        pages.join(", ")
    );
    Ok(Pictures { taken, about, seen })
}

fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_read_from_what_the_server_prints() {
        for (said, expected) in [
            (
                "  ➜  Local:   http://localhost:5173/",
                Some("http://localhost:5173"),
            ),
            (
                "Local: http://localhost:\u{1b}[1m5174\u{1b}[22m/",
                Some("http://localhost:5174"),
            ),
            (
                "API at http://localhost:9000\n- Local: http://localhost:3000",
                Some("http://localhost:3000"),
            ),
            (
                "Serving HTTP on 0.0.0.0 port 8000 (http://0.0.0.0:8000/)",
                Some("http://localhost:8000"),
            ),
            (
                "Tomcat started on port 8080 (http)",
                Some("http://localhost:8080"),
            ),
            (
                "Tomcat started on port(s): 8081 (http)",
                Some("http://localhost:8081"),
            ),
            ("https://127.0.0.1:8443/app", Some("https://127.0.0.1:8443")),
            (
                "Docs: https://example.com, https://localhost.example.com",
                None,
            ),
            ("Network: http://192.168.1.4:3000", None),
            ("transport ready, 12 reports", None),
            ("", None),
        ] {
            let first = addresses_in(said).into_iter().next().map(|(a, _)| a);
            assert_eq!(first.as_deref(), expected, "{said}");
        }
    }
}
