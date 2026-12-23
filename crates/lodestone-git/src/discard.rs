//! Removes a folder of Lodestone that holds nothing of value.

use std::io;
use std::path::{Path, PathBuf};

/// Removes a folder with everything in it, also what a program protected against writing. Links are removed and not
/// followed. It is no error when there is no such folder.
pub async fn remove_folder(folder: &Path) -> io::Result<()> {
    let folder = PathBuf::from(folder);
    let removed = tokio::task::spawn_blocking(move || match std::fs::remove_dir_all(&folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        // Somebody put a link in its place.
        Err(_) if folder.is_symlink() => std::fs::remove_file(&folder),
        Err(_) => {
            allow_writing(&folder);
            std::fs::remove_dir_all(&folder)
        }
        Ok(()) => Ok(()),
    });
    removed.await.map_err(io::Error::other)?
}

/// Lets the user change every folder below this one. What cannot be changed shows when it is removed.
#[cfg(unix)]
fn allow_writing(folder: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let _ = std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700));
        let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        // The type of the entry itself: a link to a folder is none.
        let inner = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        folders.extend(inner.map(|e| e.path()));
    }
}

#[cfg(not(unix))]
fn allow_writing(_: &Path) {}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{symlink, PermissionsExt};

    use super::*;

    #[tokio::test]
    async fn what_a_link_leads_to_stays_as_it_is() {
        let dir = tempfile::tempdir().expect("the test can be set up");
        let (own, home) = (dir.path().join("own"), dir.path().join("home"));
        std::fs::create_dir_all(home.join("out/deep")).expect("the test can be set up");
        std::fs::create_dir(&own).expect("the test can be set up");
        std::fs::write(own.join("a.txt"), "mine").expect("the test can be set up");
        symlink(&own, home.join("out/link")).expect("the test can be set up");
        let protect = |path: &Path| {
            let mode = std::fs::Permissions::from_mode(0o555);
            std::fs::set_permissions(path, mode).expect("the test can be set up");
        };
        protect(&own);
        protect(&home.join("out"));
        remove_folder(&home).await.expect("it is removed");
        assert!(!home.exists());
        let mode = std::fs::metadata(&own).expect("it is there").permissions();
        assert_eq!(mode.mode() & 0o777, 0o555);
        assert!(own.join("a.txt").exists());
        remove_folder(&home).await.expect("it is gone already");
    }
}
