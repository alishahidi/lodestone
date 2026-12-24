//! Sessions that the user starts themselves.
#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use lodestone_orchestrator::own::{listen, report, OwnSession, OwnSessions, Used};

async fn until(what: impl Fn() -> bool) {
    for _ in 0..200 {
        if what() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("it did not come");
}

#[tokio::test]
async fn an_own_session_is_seen_while_it_runs_with_its_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("claude");
    let project = config.join("projects/-work-billing-api");
    std::fs::create_dir_all(project.join("s1/subagents")).unwrap();
    let line = |id: &str, output: i64| {
        format!(
            r#"{{"type":"assistant","message":{{"id":"{id}","content":[{{"type":"text","text":"a secret plan"}}],"usage":{{"input_tokens":10,"output_tokens":{output},"cache_read_input_tokens":100}}}}}}"#
        ) + "\n"
    };
    // One message in two parts counts once. Another session does not count.
    std::fs::write(project.join("s1.jsonl"), line("m1", 1) + &line("m1", 5)).unwrap();
    std::fs::write(project.join("s1/subagents/a.jsonl"), line("m2", 7)).unwrap();
    std::fs::write(project.join("s2.jsonl"), line("m3", 1000)).unwrap();

    let session = OwnSession {
        id: "s1".into(),
        folder: "/work/billing-api".into(),
        guarded: false,
        started_at: 1,
        tokens: None,
    };
    // It begins before the window is open.
    let data = dir.path().to_owned();
    let used = Used::new(&config, "s1");
    let runs = tokio::spawn(async move { report(&data, session, Some(used)).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let seen = OwnSessions::default();
    let (data, heard) = (dir.path().to_owned(), seen.clone());
    tokio::spawn(async move { listen(&data, heard).await });

    until(|| !seen.now().is_empty()).await;
    let now = seen.now();
    let tokens = now[0].tokens.unwrap();
    assert_eq!(
        (tokens.input, tokens.output, tokens.cache_read),
        (20, 12, 200)
    );
    assert!(!format!("{now:?}").contains("secret plan"));
    let socket = dir.path().join("own-sessions.sock");
    let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    // What is no report changes nothing, and the end of a session is seen.
    let mut other = std::os::unix::net::UnixStream::connect(&socket).unwrap();
    other.write_all(b"hello\n").unwrap();
    runs.abort();
    until(|| seen.now().is_empty()).await;
}
