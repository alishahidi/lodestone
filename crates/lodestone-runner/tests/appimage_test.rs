//! What a session gets when Lodestone runs as an AppImage.
#![cfg(unix)]

use std::process::Command;

use lodestone_runner::{ClaudeRunner, RunSpec};

const INSIDE: &str = "LODESTONE_TEST_INSIDE";

/// Runs itself again with the environment of an AppImage, because the environment belongs to the whole process.
#[test]
fn a_session_gets_the_path_of_the_user() {
    if std::env::var_os(INSIDE).is_none() {
        let again = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_session_gets_the_path_of_the_user"])
            .env(INSIDE, "1")
            .env("APPDIR", "/tmp/.mount_L")
            .env(
                "PATH",
                "/tmp/.mount_L/usr/bin/:/tmp/.mount_L/usr/sbin/:/home/you/bin:/usr/bin",
            )
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&again.stdout);
        assert!(again.status.success(), "{said}");
        return;
    }
    let spec = RunSpec::new("/work", "Hello");
    let command = ClaudeRunner::new("/opt/claude/claude").by_hand(&spec, "s1");
    let path = command.get_envs().find(|(name, _)| *name == "PATH");
    // The folder of the program comes last, so that `node` beside it is found.
    let mine = "/home/you/bin:/usr/bin:/opt/claude";
    assert_eq!(path.unwrap().1.unwrap(), mine);
}
