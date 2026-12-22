//! Careful reading in a project's folder, whose contents may come from a stranger: a link could lead
//! out of the project, and a device would never end.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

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
pub(crate) fn folder(
    root: &Path,
    names: &[&str],
    create: bool,
) -> Result<Option<PathBuf>, FileError> {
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
pub(crate) fn read(path: &Path) -> Result<Option<String>, FileError> {
    read_plain(path, fs::symlink_metadata(path))
}

/// Like [`read`], for a file of the user's own, which may be a link.
pub(crate) fn read_own(path: &Path) -> Result<Option<String>, FileError> {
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
    fs::read_to_string(path).map(Some).map_err(at(path))
}

/// Refuses a size that [`read`] would refuse later.
pub(crate) fn check_size(path: &Path, bytes: u64) -> Result<(), FileError> {
    if bytes > MAX_BYTES {
        return Err(FileError::TooLarge(path.to_owned()));
    }
    Ok(())
}

fn found(path: &Path, meta: io::Result<Metadata>) -> Result<Option<Metadata>, FileError> {
    match meta {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(at(path)(e)),
    }
}

/// Says which file an error is about.
pub(crate) fn at(path: &Path) -> impl FnOnce(io::Error) -> FileError + '_ {
    move |source| FileError::Io {
        path: path.to_owned(),
        source,
    }
}
