//! What somebody can drop into the Inbox, and what is refused.

use std::path::{Path, PathBuf};

use lodestone_domain::MaterialContent;
use lodestone_inbox::{gather, Dropped};
use lodestone_store::NewDrop;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nand more";

fn file(folder: &Path, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = folder.join(name);
    std::fs::create_dir_all(path.parent().expect("the test can be set up"))
        .expect("the test can be set up");
    std::fs::write(&path, bytes).expect("the test can be set up");
    path
}

async fn material(text: &str, paths: &[PathBuf]) -> NewDrop {
    match gather(text, paths).await {
        Ok(Dropped::Material(new)) => new,
        other => panic!("no material: {other:?}"),
    }
}

async fn refused(text: &str, paths: &[PathBuf]) -> String {
    match gather(text, paths).await {
        Err(why) => why.to_string(),
        other => panic!("not refused: {other:?}"),
    }
}

fn names(new: &NewDrop) -> Vec<&str> {
    new.material.iter().map(|p| p.name.as_str()).collect()
}

fn text_of(new: &NewDrop, at: usize) -> &str {
    match &new.material[at].content {
        MaterialContent::Text(text) => text,
        MaterialContent::File { .. } => panic!("it is a file"),
    }
}

#[tokio::test]
async fn text_and_files_become_one_drop() {
    let dir = tempfile::tempdir().unwrap();
    let chat = file(dir.path(), "a/chat.txt", b"\xEF\xBB\xBFMina: no floats");
    let twin = file(dir.path(), "b/chat.txt", "Jon: agreed");
    // The name of a file says nothing about what it is.
    let shot = file(dir.path(), "screen.txt", PNG);
    let new = material("\n## Notes from Thursday\n\n- one\n", &[chat, twin, shot]).await;
    assert_eq!(new.name, "Notes from Thursday and 3 more");
    assert_eq!(
        names(&new),
        ["Pasted text", "chat.txt", "chat.txt (2)", "screen.txt"]
    );
    assert_eq!(text_of(&new, 1), "Mina: no floats");
    let MaterialContent::File { media_type, bytes } = &new.material[3].content else {
        panic!("it is a picture");
    };
    assert_eq!((media_type.as_str(), &bytes[..]), ("image/png", PNG));
    // Nobody looked into the picture, and the user should know.
    assert_eq!(new.notes.len(), 1);
    assert!(new.notes[0].contains("screen.txt"), "{:?}", new.notes);
}

#[tokio::test]
async fn a_secret_never_becomes_material() {
    let key = format!("ghp_{}", "a1".repeat(12));
    let new = material(&format!("Token {key}\nDB_PASSWORD=hunter2 works"), &[]).await;
    assert_eq!(
        text_of(&new, 0),
        "Token [hidden]\nDB_PASSWORD=[hidden] works"
    );
    assert_eq!(new.name, "Token [hidden]");
    assert!(new.notes[0].starts_with("2 words"), "{:?}", new.notes);

    let dir = tempfile::tempdir().unwrap();
    let env = file(dir.path(), ".env", "A=b");
    assert!(refused("", &[env]).await.contains("can hold secrets"));
}

#[tokio::test]
async fn a_folder_gives_what_somebody_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("notes");
    file(&root, "meeting.md", "One.");
    file(&root, "2026/plan.TXT", "Two.");
    file(&root, "2026/board.png", PNG);
    file(&root, "broken.txt", b"\xFF\xFE\x00");
    file(&root, "secrets.txt", "x");
    file(&root, "main.rs", "fn main() {}");
    file(&root, ".git/notes.md", "no");
    file(&root, "node_modules/x/README.md", "no");
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", root.join("out.txt")).unwrap();
    let new = material("", std::slice::from_ref(&root)).await;
    assert_eq!(new.name, "notes");
    assert_eq!(
        names(&new),
        ["meeting.md", "2026/board.png", "2026/plan.TXT"]
    );
    let left: Vec<_> = new
        .notes
        .iter()
        .filter(|n| n.contains("left out"))
        .collect();
    assert_eq!(left.len(), 2, "{:?}", new.notes);

    let empty = dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert!(refused("", &[empty]).await.contains("no text"));
}

#[tokio::test]
async fn a_folder_with_a_setup_is_imported_instead() {
    let dir = tempfile::tempdir().unwrap();
    let setup = dir.path().join("setup");
    file(&setup, ".claude/rules/tests.md", "Test first.");
    let paths = [setup.clone()];
    assert_eq!(gather(" ", &paths).await, Ok(Dropped::Setup(setup.clone())));
    // Documents alone say nothing about what they should become.
    let docs = dir.path().join("docs-only");
    file(&docs, "docs/glossary.md", "An invoice is open.");
    assert_eq!(names(&material("", &[docs]).await), ["docs/glossary.md"]);
    // With a text of the user it is material: the user says something about it.
    file(&setup, "readme.md", "Hello.");
    let new = material("Look at this", &paths).await;
    assert_eq!(names(&new), ["Pasted text", "readme.md"]);
}

#[tokio::test]
async fn too_much_is_refused_and_not_cut() {
    assert!(refused(" \n", &[]).await.contains("Paste a text"));
    let long = "ü".repeat(200_000);
    assert_eq!(text_of(&material(&long, &[]).await, 0).len(), 400_000);
    assert!(refused(&format!("{long}x"), &[]).await.contains("400 kB"));

    let dir = tempfile::tempdir().unwrap();
    let mut large = PNG.to_vec();
    large.resize(3_500_001, 0);
    let large = file(dir.path(), "large.png", large);
    assert!(refused("", &[large]).await.contains("3.5 MB"));
    let huge = file(dir.path(), "huge.bin", vec![b'x'; 10_000_001]);
    assert!(refused("", &[huge]).await.contains("10 MB"));
    let shots = |n| (0..n).map(|n| file(dir.path(), &format!("{n}.png"), PNG));
    let shots: Vec<_> = shots(11).collect();
    assert!(refused("", &shots).await.contains("At most 10"));
    assert_eq!(material("", &shots[..10]).await.material.len(), 10);
    let texts: Vec<_> = (0..51)
        .map(|n| file(dir.path(), &format!("{n}.md"), "x"))
        .collect();
    assert!(refused("", &texts).await.contains("more than 50"));

    let zip = file(dir.path(), "a.zip", b"PK\x03\x04\xFF\x00");
    assert!(refused("", &[zip]).await.contains("a.zip cannot be read"));
    let gone = dir.path().join("gone.md");
    assert!(refused("", &[gone]).await.contains("not there any more"));
}
