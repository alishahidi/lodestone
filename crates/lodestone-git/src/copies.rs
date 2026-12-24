//! Copies of the user's own files that git ignores, such as `.env`, in the folder of a task. Their names stand beside what
//! git knows of that folder, so that no commit and no checkpoint ever has them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::command::GitError;
use crate::Git;

/// The file with their names, in git's own folder for the worktree.
const LIST: &str = "lodestone-copies";
/// The file with what each of them was when it was copied, so that a copy which somebody changed is known.
const SUMS: &str = "lodestone-copies-sums";
/// Largest file that is looked through for values.
const MAX_READ: u64 = 256 * 1024;
/// Shortest value that is hidden when its name says that it is a secret.
const MIN_VALUE: usize = 6;
/// Shortest other value that is hidden.
const MIN_OTHER: usize = 8;

/// Why a file was not copied. The texts are for people.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    /// The user has no such file.
    #[error("{0} is not in your folder of the project, so it could not be copied. Add it, or take it out of the project's settings.")]
    Missing(String),
    /// Its copy could get into a commit.
    #[error("{0} is not copied, because git does not ignore it and it could be committed. Add it to .gitignore and commit that, or take it out of the project's settings.")]
    NotIgnored(String),
    /// A link leads out of the project.
    #[error("{0} is not copied, because a link leads out of the folder.")]
    Outside(String),
    /// The disk.
    #[error("{0} could not be copied: {1}")]
    Io(String, std::io::Error),
    /// Git could not answer.
    #[error(transparent)]
    Git(#[from] GitError),
}

/// Git's own folder for a worktree. `.git` in there is a file that names it.
fn git_folder(folder: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(folder.join(".git")).ok()?;
    Some(folder.join(text.trim().strip_prefix("gitdir:")?.trim()))
}

/// The names of the copies in a folder.
pub fn copied(folder: &Path) -> Vec<String> {
    let list = git_folder(folder).map(|f| f.join(LIST));
    let text = list.and_then(|l| std::fs::read_to_string(l).ok());
    text.unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn sum(bytes: &[u8]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// What each copy was when it was made, by its name.
fn sums(folder: &Path) -> HashMap<String, String> {
    let list = git_folder(folder).map(|f| f.join(SUMS));
    let text = list.and_then(|l| std::fs::read_to_string(l).ok());
    let text = text.unwrap_or_default();
    let lines = text.lines().filter_map(|l| l.split_once(' '));
    lines.map(|(s, n)| (n.to_owned(), s.to_owned())).collect()
}

/// Copies these files of the user's folder `root` into a worktree, over older copies. Only what git ignores there: anything
/// else could be committed. A copy that somebody changed there stays as it is.
pub async fn put_copies(root: &Path, folder: &Path, files: &[String]) -> Result<(), CopyError> {
    // What is not copied any more must not stay either.
    let before = copied(folder);
    let old: Vec<_> = before
        .iter()
        .filter(|f| !files.contains(f))
        .cloned()
        .collect();
    remove_same(root, folder, &old)?;
    // One that was changed there stays, and must stay known: it can have the same secrets.
    let there = |f: &String| folder.join(f).symlink_metadata().is_ok();
    let left: Vec<_> = old.into_iter().filter(there).collect();
    if files.is_empty() {
        return note(folder, &left);
    }
    let ignored = Git.ignored_of(folder, files).await?;
    if let Some(open) = files.iter().find(|f| !ignored.contains(f)) {
        return Err(CopyError::NotIgnored(open.clone()));
    }
    // First their names: a copy that nobody knows of could be shown.
    note(folder, &[files, &left].concat())?;
    let mut sums = sums(folder);
    for file in files {
        copy_one(root, folder, file, &mut sums)?;
    }
    let lines = sums.iter().map(|(name, sum)| format!("{sum} {name}\n"));
    write_own(folder, SUMS, &lines.collect::<String>())
}

fn note(folder: &Path, files: &[String]) -> Result<(), CopyError> {
    write_own(folder, LIST, &files.join("\n"))
}

fn write_own(folder: &Path, name: &str, text: &str) -> Result<(), CopyError> {
    let Some(own) = git_folder(folder) else {
        let missing = std::io::Error::other("the folder is no worktree");
        return Err(CopyError::Io("The list".into(), missing));
    };
    let written = std::fs::write(own.join(name), text);
    written.map_err(|e| CopyError::Io("The list".into(), e))
}

fn copy_one(
    root: &Path,
    folder: &Path,
    file: &str,
    sums: &mut HashMap<String, String>,
) -> Result<(), CopyError> {
    let io = |e| CopyError::Io(file.to_owned(), e);
    let from = root.join(file);
    if !from.is_file() {
        return Err(CopyError::Missing(file.to_owned()));
    }
    let to = folder.join(file);
    let parent = to.parent().unwrap_or(folder);
    std::fs::create_dir_all(parent).map_err(io)?;
    let (real_from, real_root) = (
        from.canonicalize().map_err(io)?,
        root.canonicalize().map_err(io)?,
    );
    let (real_parent, real_folder) = (
        parent.canonicalize().map_err(io)?,
        folder.canonicalize().map_err(io)?,
    );
    let is_link = to.symlink_metadata().is_ok_and(|m| m.is_symlink());
    if !real_from.starts_with(real_root) || !real_parent.starts_with(real_folder) || is_link {
        return Err(CopyError::Outside(file.to_owned()));
    }
    let new = sum(&std::fs::read(&from).map_err(io)?);
    if to.exists() {
        let now = sum(&std::fs::read(&to).map_err(io)?);
        if now != new && sums.get(file) != Some(&now) {
            // Somebody changed it here, for example for a database of their own.
            return Ok(());
        }
    }
    std::fs::copy(&from, &to).map_err(io)?;
    sums.insert(file.to_owned(), new);
    Ok(())
}

/// Takes the copies out of a folder that are still as they were made. One that was changed there stays.
pub fn take_copies(root: &Path, folder: &Path) -> Result<(), CopyError> {
    remove_same(root, folder, &copied(folder))
}

fn remove_same(root: &Path, folder: &Path, files: &[String]) -> Result<(), CopyError> {
    let sums = sums(folder);
    for file in files {
        let Ok(copy) = std::fs::read(folder.join(file)) else {
            continue;
        };
        // The user's own file can have changed since.
        let is_as_made = sums.get(file) == Some(&sum(&copy));
        if is_as_made || std::fs::read(root.join(file)).is_ok_and(|own| own == copy) {
            let removed = std::fs::remove_file(folder.join(file));
            removed.map_err(|e| CopyError::Io(file.clone(), e))?;
        }
    }
    Ok(())
}

/// Words in a name that say that its value is a secret, also inside a longer word.
const SECRET_NAMES: [&str; 6] = ["pass", "secret", "token", "key", "pwd", "credential"];
/// The same as whole words: inside others they mean something else, as in `SHIPPING`.
const SECRET_WORDS: [&str; 4] = ["pin", "otp", "pat", "auth"];

/// Whether a value may be a secret. Ordinary words and paths are not: without them no log could be read.
fn tells_something(name: &str, value: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(|c: char| !c.is_alphanumeric());
    let is_named =
        SECRET_NAMES.iter().any(|n| name.contains(n)) || words.any(|w| SECRET_WORDS.contains(&w));
    let is_word = value
        .chars()
        .all(|c| c.is_alphabetic() || matches!(c, '_' | '-' | ' '));
    let length = value.chars().count();
    if is_named {
        return length >= MIN_VALUE;
    }
    length >= MIN_OTHER && !value.starts_with(['/', '.', '~']) && !is_word
}

/// The password in an address such as `postgres://user:password@host`.
fn password_of(line: &str) -> Option<&str> {
    let (who, _) = line.split_once("://")?.1.rsplit_once('@')?;
    let password = who.split_once(':')?.1;
    (password.len() >= 4).then_some(password)
}

/// What may be a secret in one line, also with the note that can stand behind a value.
fn values_in(line: &str) -> Vec<String> {
    let line = line.trim();
    if line.starts_with('#') || (line.starts_with("//") && !line.contains('=')) {
        return vec![];
    }
    let mut pairs: Vec<_> = ['=', ':']
        .iter()
        .filter_map(|c| line.split_once(*c))
        .collect();
    // A line without a name, or one that only ends in the sign, as base64 does.
    if pairs.iter().all(|(_, v)| v.trim_matches('=').is_empty()) {
        pairs = vec![("", line)];
    }
    let bare = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';');
    let mut values: Vec<String> = password_of(line).map(str::to_owned).into_iter().collect();
    for (name, value) in pairs {
        let short = value.split_once(" #").map_or(value, |(before, _)| before);
        for value in [value, short].map(|v| v.trim_matches(bare)) {
            if tells_something(name, value) {
                values.push(value.to_owned());
            }
        }
    }
    values
}

/// The values in the copies of a folder, as in [`values_in_files`].
pub fn values_of_copies(folder: &Path) -> Vec<String> {
    values_in_files(folder, &copied(folder))
}

/// The values in these files of a folder, longest first, so that they can be taken out of what programs print: what stands
/// after `=` or `:` in a line, passwords in addresses, and whole lines of files that have no names.
pub fn values_in_files(folder: &Path, files: &[String]) -> Vec<String> {
    let mut values = Vec::new();
    for file in files {
        let path = folder.join(file);
        if !path.metadata().is_ok_and(|m| m.len() <= MAX_READ) {
            continue;
        }
        let text = std::fs::read(&path).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        values.extend(text.lines().flat_map(values_in));
    }
    values.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    values.dedup();
    values
}
