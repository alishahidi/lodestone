//! Shared by the tests that run small programs of their own.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// Writes an executable script to `path`.
///
/// `cp` writes the final file, not this process. A test in another thread can start a program at
/// any moment, and that program briefly inherits every file open here. A script still open for
/// writing cannot be run: "Text file busy".
pub fn write_program(path: &Path, text: &str) {
    let draft = path.with_extension("draft");
    std::fs::write(&draft, text).expect("the test can be set up");
    let copied = Command::new("cp").arg(&draft).arg(path).status();
    assert!(copied.expect("the test can be set up").success());
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("the test can be set up");
}
