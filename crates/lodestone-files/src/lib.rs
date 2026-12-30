//! Careful reading and writing in a project's folder, whose contents may come from a stranger: a link
//! could lead out of the project, and a device would never end.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A larger file is not one of ours.
pub const MAX_BYTES: u64 = 1024 * 1024;

/// Why a file was not read or written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// A link could lead out of the project.
    #[error("{} is a link or not an ordinary file or folder. Lodestone does not follow it.", .0.display())]
    NotPlain(PathBuf),
    /// Too large to be a document or a prompt.
    #[error("{} is larger than 1 MB.", .0.display())]
    TooLarge(PathBuf),
    /// Not a text, or in letters that Lodestone does not read.
    #[error("{} is not a text that can be shown.", .0.display())]
    NotText(PathBuf),
    /// The file could not be read or written.
    #[error("{} could not be read or written: {source}", .path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// Underlying error.
        source: io::Error,
    },
}

/// The folder `names` below `root`, from the outside in, made when `create`. `None` when it is not there.
pub fn folder(root: &Path, names: &[&str], create: bool) -> Result<Option<PathBuf>, FileError> {
    let mut path = root.to_owned();
    for name in names {
        path.push(name);
        match found(&path, fs::symlink_metadata(&path))? {
            Some(meta) if meta.is_dir() => {}
            Some(_) => return Err(FileError::NotPlain(path)),
            None if create => fs::create_dir(&path).map_err(at(&path))?,
            None => return Ok(None),
        }
    }
    Ok(Some(path))
}

/// The text of a file in the project. A link is refused. `None` when there is no file.
pub fn read(path: &Path) -> Result<Option<String>, FileError> {
    read_plain(path, fs::symlink_metadata(path))
}

/// Like [`read`], for a file of the user's own, which may be a link.
pub fn read_own(path: &Path) -> Result<Option<String>, FileError> {
    read_plain(path, fs::metadata(path))
}

fn read_plain(path: &Path, meta: io::Result<Metadata>) -> Result<Option<String>, FileError> {
    let Some(meta) = found(path, meta)? else {
        return Ok(None);
    };
    if !meta.is_file() {
        return Err(FileError::NotPlain(path.to_owned()));
    }
    check_size(path, meta.len())?;
    fs::read_to_string(path)
        .map(Some)
        .map_err(|e| match e.kind() {
            ErrorKind::InvalidData => FileError::NotText(path.to_owned()),
            _ => at(path)(e),
        })
}

/// Refuses a size that [`read`] would refuse later.
pub fn check_size(path: &Path, bytes: u64) -> Result<(), FileError> {
    if bytes > MAX_BYTES {
        return Err(FileError::TooLarge(path.to_owned()));
    }
    Ok(())
}

/// Writes a file so that a crash never leaves half of it: next to it first, and then under its name. Who
/// may read the file stays as it was. A link is refused.
pub fn write(path: &Path, text: &str) -> Result<(), FileError> {
    check_size(path, text.len() as u64)?;
    let before = found(path, fs::symlink_metadata(path))?;
    if before.as_ref().is_some_and(|meta| !meta.is_file()) {
        return Err(FileError::NotPlain(path.to_owned()));
    }
    let (mut file, half) = new_file_beside(path).map_err(at(path))?;
    let mut fill = || {
        if let Some(meta) = &before {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&half, path)
    };
    fill().map_err(|source| {
        // The error to report is the first one.
        let _ = fs::remove_file(&half);
        at(path)(source)
    })
}

/// Lets everybody who may read a file also start it. Windows knows by the name what is a program.
pub fn make_executable(path: &Path) -> Result<(), FileError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path).map_err(at(path))?.permissions();
        let mode = permissions.mode();
        permissions.set_mode(mode | ((mode & 0o444) >> 2));
        fs::set_permissions(path, permissions).map_err(at(path))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Whether a file can be started as a program. Never on Windows.
pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o100 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Makes a new file with a name of its own beside `path`. Never opens one that is there: it could be a
/// link.
fn new_file_beside(path: &Path) -> io::Result<(fs::File, PathBuf)> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    loop {
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let half = path.with_file_name(format!(".{name}.{}-{count}.new", std::process::id()));
        match fs::File::create_new(&half) {
            Ok(file) => return Ok((file, half)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

fn found(path: &Path, meta: io::Result<Metadata>) -> Result<Option<Metadata>, FileError> {
    match meta {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(at(path)(e)),
    }
}

/// Says which file an error is about.
pub fn at(path: &Path) -> impl FnOnce(io::Error) -> FileError + '_ {
    move |source| FileError::Io {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_whole_and_nothing_stays_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        write(&path, "one").unwrap();
        write(&path, "two").unwrap();
        assert_eq!(read(&path).unwrap().as_deref(), Some("two"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(write(dir.path(), "x").is_err());
        let long = "x".repeat(MAX_BYTES as usize + 1);
        assert!(matches!(write(&path, &long), Err(FileError::TooLarge(_))));
    }

    #[cfg(unix)]
    #[test]
    fn who_may_read_a_file_stays_and_a_link_is_refused() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keys.json");
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        write(&path, "{ }").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(!is_executable(&path));
        make_executable(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert!(is_executable(&path));

        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert!(matches!(write(&link, "x"), Err(FileError::NotPlain(_))));
        assert_eq!(read(&path).unwrap().as_deref(), Some("{ }"));
        // Also a folder on the way.
        symlink(dir.path(), dir.path().join("out")).unwrap();
        let through = folder(dir.path(), &["out", "x"], true);
        assert!(matches!(through, Err(FileError::NotPlain(_))));
    }
}
