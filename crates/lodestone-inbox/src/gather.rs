//! Reads what somebody dropped: pasted text, files, pictures, or a folder.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use lodestone_context::secrets::{find, is_secret, mask};
use lodestone_domain::text::visible;
use lodestone_domain::{InboxKind, LibraryKind, Material, MaterialContent, SourceKind};
use lodestone_library::look_at;
use lodestone_store::NewDrop;

/// Most text of one drop, in bytes: about 100,000 tokens, which one session still reads with care.
const MAX_TEXT: usize = 400_000;

/// Most parts of one drop.
const MAX_PARTS: usize = 50;

/// Most pictures and PDFs of one drop.
const MAX_FILES: usize = 10;

/// The largest picture, in bytes. It is a third longer on its way, and 5 MB is the most then.
const MAX_PICTURE: usize = 3_500_000;

/// The largest PDF, and the most of all files together, in bytes.
const MAX_PDF: usize = 10_000_000;
const MAX_ALL_FILES: usize = 20_000_000;

/// Most names that are read in a folder and everything below it.
const MAX_NAMES: usize = 5_000;

/// How deep a folder is read.
const MAX_DEPTH: usize = 8;

/// Folders that a program fills. Hidden ones are left out too.
const MADE: [&str; 5] = ["node_modules", "target", "dist", "build", "__pycache__"];

/// Endings of the files in a folder that somebody wrote for people. Code is no material.
const WRITTEN: [&str; 15] = [
    "md", "markdown", "txt", "text", "rst", "adoc", "org", "html", "htm", "csv", "eml", "vtt",
    "srt", "json", "log",
];

/// Endings of pictures and PDFs.
const SHOWN: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "pdf"];

/// The name of the text that was pasted.
const PASTED: &str = "Pasted text";

/// How many characters of the first line name a text.
const TITLE: usize = 60;

/// How many files are named one by one when they are left out.
const NAMED: usize = 5;

/// Why something that was dropped cannot be read. The texts are for people.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct GatherError(pub String);

/// What somebody dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Material for proposals.
    Material(NewDrop),
    /// A folder that already holds rules, skills and so on. It is imported as it is, and nobody has to
    /// guess what it means.
    Setup(PathBuf),
}

/// Reads files or folders that belong to a request. A folder with rules is read like any other. Nothing is written.
pub async fn gather_files(paths: &[PathBuf]) -> Result<NewDrop, GatherError> {
    let paths = paths.to_owned();
    let work = tokio::task::spawn_blocking(move || read_all("", &paths));
    work.await
        .map_err(|e| GatherError(format!("Reading the files stopped: {e}")))?
}

/// Reads what was dropped: a text, and files or folders by their paths. Nothing is written.
pub async fn gather(text: &str, paths: &[PathBuf]) -> Result<Dropped, GatherError> {
    if let ([folder], true) = (paths, text.trim().is_empty()) {
        if folder.is_dir() && is_setup(folder).await? {
            return Ok(Dropped::Setup(folder.clone()));
        }
    }
    let (text, paths) = (text.to_owned(), paths.to_owned());
    let work = tokio::task::spawn_blocking(move || read_all(&text, &paths));
    let new = work
        .await
        .map_err(|e| GatherError(format!("Reading the files stopped: {e}")))??;
    Ok(Dropped::Material(new))
}

/// Refuses more than what one session still reads with care.
pub fn check_all(parts: &[Material]) -> Result<(), GatherError> {
    let mut found = Gathered::default();
    for part in parts {
        found.add(&part.name, MaterialContent::Text(String::new()))?;
        match &part.content {
            MaterialContent::Text(text) => found.text += text.len(),
            MaterialContent::File { bytes, .. } => found.count_file(bytes.len())?,
        }
    }
    match found.text > MAX_TEXT {
        true => Err(too_much()),
        false => Ok(()),
    }
}

/// Whether a folder has files that Claude Code reads. Documents alone are material.
async fn is_setup(folder: &Path) -> Result<bool, GatherError> {
    let address = folder.to_string_lossy();
    let look = look_at(SourceKind::Folder, &address)
        .await
        .map_err(|e| GatherError(e.to_string()))?;
    let mut kinds = look.items.iter().map(|i| i.body.kind());
    Ok(look.is_pack || kinds.any(|kind| kind != LibraryKind::Context))
}

fn read_all(text: &str, paths: &[PathBuf]) -> Result<NewDrop, GatherError> {
    let mut found = Gathered::default();
    let mut names = Vec::new();
    if !text.trim().is_empty() {
        names.push(first_line(text));
        found.text(PASTED, text.trim())?;
    }
    for path in paths {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let name = name.to_string_lossy().into_owned();
        // What the user chose may be a link. What is inside a folder may not.
        let meta = fs::metadata(path).map_err(|e| unread(&name, &e))?;
        if meta.is_dir() {
            found.folder(path)?;
        } else if let Err(why) = found.file(path, &name)? {
            return Err(GatherError(format!("{name} cannot be read: {why}.")));
        }
        names.push(name);
    }
    if found.parts.is_empty() {
        let why = match names.is_empty() {
            true => "Paste a text or add a file first.".to_owned(),
            false => "There is no text, picture or PDF in this folder.".to_owned(),
        };
        return Err(GatherError(why));
    }
    let names: Vec<_> = names.iter().map(|name| plain_name(name)).collect();
    let name = match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first, rest @ ..] => format!("{first} and {} more", rest.len()),
    };
    found.tell_the_user();
    Ok(NewDrop {
        kind: InboxKind::Dropped,
        name,
        material: found.parts,
        notes: found.notes,
    })
}

/// A name in one line, without a secret and without what nobody sees.
fn plain_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    mask(&visible(&words.join(" ")))
}

/// What a text is called: its first line, without the signs of a title.
fn first_line(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let line = line.trim_start_matches(['#', '-', '*', '>', ' ']).trim();
    if line.is_empty() {
        return PASTED.to_owned();
    }
    // It is shown in a list, and it can hold a secret like any other line.
    let line = mask(line);
    match line.char_indices().nth(TITLE) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

fn unread(name: &str, error: &io::Error) -> GatherError {
    GatherError(match error.kind() {
        io::ErrorKind::NotFound => format!("{name} is not there any more."),
        _ => format!("{name} cannot be read: {error}."),
    })
}

fn too_much() -> GatherError {
    let kilobytes = MAX_TEXT / 1_000;
    GatherError(format!(
        "This is more than {kilobytes} kB of text, too much to read at once. Drop the part that matters."
    ))
}

/// The parts while they are read.
#[derive(Default)]
struct Gathered {
    parts: Vec<Material>,
    notes: Vec<String>,
    /// Bytes of text, and of files.
    text: usize,
    bytes: usize,
    files: usize,
    /// Texts in which secrets were hidden, with how many.
    hidden: Vec<(String, usize)>,
    /// Files that no check for secrets can look into.
    unseen: Vec<String>,
    /// Files that were left out, each with the reason.
    left_out: Vec<String>,
    /// What else is in the folders: links, code, other formats, and folders that are too deep.
    others: Vec<String>,
}

impl Gathered {
    fn add(&mut self, name: &str, content: MaterialContent) -> Result<String, GatherError> {
        if self.parts.len() == MAX_PARTS {
            return Err(GatherError(format!(
                "These are more than {MAX_PARTS} files. Drop those that matter."
            )));
        }
        let name = &plain_name(name);
        // Two files of different folders can have one name. A proposal says which one it is from.
        let is_taken = |name: &str| self.parts.iter().any(|p| p.name == name);
        let name = match is_taken(name) {
            false => name.to_owned(),
            true => (2..)
                .map(|n| format!("{name} ({n})"))
                .find(|n| !is_taken(n))
                .unwrap_or_default(),
        };
        self.parts.push(Material {
            name: name.clone(),
            content,
        });
        Ok(name)
    }

    fn count_file(&mut self, bytes: usize) -> Result<(), GatherError> {
        self.bytes += bytes;
        self.files += 1;
        if self.files > MAX_FILES || self.bytes > MAX_ALL_FILES {
            let megabytes = MAX_ALL_FILES / 1_000_000;
            return Err(GatherError(format!(
                "At most {MAX_FILES} pictures and PDFs, and {megabytes} MB of them, can be read at once."
            )));
        }
        Ok(())
    }

    fn text(&mut self, name: &str, text: &str) -> Result<(), GatherError> {
        self.text += text.len();
        if self.text > MAX_TEXT {
            return Err(too_much());
        }
        let plain = visible(text);
        let secrets = find(&plain).len();
        let is_plain = plain.len() == text.len();
        let name = self.add(name, MaterialContent::Text(mask(&plain)))?;
        if !is_plain {
            self.notes.push(format!(
                "Characters in {name} that nobody can see were taken out."
            ));
        }
        if secrets > 0 {
            self.hidden.push((name, secrets));
        }
        Ok(())
    }

    /// Reads one file. The inner error says why this file cannot be used, the outer one why nothing can.
    fn file(&mut self, path: &Path, name: &str) -> Result<Result<(), String>, GatherError> {
        if is_secret(name) {
            return Ok(Err("a file with this name can hold secrets".into()));
        }
        let bytes = match read_bytes(path, MAX_PDF) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                let megabytes = MAX_PDF / 1_000_000;
                return Ok(Err(format!("it is larger than {megabytes} MB")));
            }
            Err(e) => return Ok(Err(e.to_string())),
        };
        let Some(media_type) = media_type(&bytes) else {
            let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            return match std::str::from_utf8(text) {
                Ok(text) if text.contains('\0') => Ok(Err(NO_TEXT.into())),
                Ok(text) if text.trim().is_empty() => Ok(Err("it is empty".into())),
                Ok(text) => self.text(name, text).map(Ok),
                Err(_) => Ok(Err(NO_TEXT.into())),
            };
        };
        if media_type != PDF && bytes.len() > MAX_PICTURE {
            return Ok(Err("a picture can have at most 3.5 MB".into()));
        }
        self.count_file(bytes.len())?;
        let media_type = media_type.to_owned();
        let name = self.add(name, MaterialContent::File { media_type, bytes })?;
        self.unseen.push(name);
        Ok(Ok(()))
    }

    /// Reads the texts, pictures and PDFs in a folder and below it.
    fn folder(&mut self, root: &Path) -> Result<(), GatherError> {
        let mut names = 0;
        // Sorted, so that the same folder always gives the same material.
        let mut open = BTreeSet::from([(String::new(), 0)]);
        while let Some((inside, depth)) = open.pop_first() {
            let folder = root.join(&inside);
            let entries = match fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(e) if inside.is_empty() => return Err(unread("The folder", &e)),
                Err(e) => {
                    self.left_out.push(format!("{inside} was left out: {e}."));
                    continue;
                }
            };
            let mut entries: Vec<_> = entries.flatten().take(MAX_NAMES + 1).collect();
            entries.sort_by_key(fs::DirEntry::file_name);
            names += entries.len();
            if names > MAX_NAMES {
                return Err(GatherError(
                    "There are too many files in this folder. Drop a smaller one.".into(),
                ));
            }
            for entry in entries {
                // A name that is no text belongs to nobody's notes.
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let whole = match inside.as_str() {
                    "" => name.clone(),
                    _ => format!("{inside}/{name}"),
                };
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if name.starts_with('.') || MADE.contains(&name.as_str()) {
                    continue;
                }
                if kind.is_dir() {
                    match depth < MAX_DEPTH {
                        true => drop(open.insert((whole, depth + 1))),
                        false => self.others.push(whole),
                    }
                } else if kind.is_file() && is_material(&name) {
                    if let Err(why) = self.file(&entry.path(), &whole)? {
                        self.left_out.push(format!("{whole} was left out: {why}."));
                    }
                } else {
                    self.others.push(whole);
                }
            }
        }
        Ok(())
    }

    fn tell_the_user(&mut self) {
        for (name, count) in &self.hidden {
            let what = match count {
                1 => "What looks like a secret".to_owned(),
                n => format!("{n} words that look like secrets"),
            };
            self.notes
                .push(format!("{what} in {name} was replaced by [hidden]."));
        }
        if !self.unseen.is_empty() {
            let names = self.unseen.join(", ");
            self.notes.push(format!(
                "Lodestone cannot look for secrets in {names}. Claude Code sees all of it."
            ));
        }
        let more = self.left_out.len().saturating_sub(NAMED);
        self.notes.extend(self.left_out.drain(..).take(NAMED));
        if more > 0 {
            self.notes.push(format!("{more} more files were left out."));
        }
        if !self.others.is_empty() {
            let more = self.others.len().saturating_sub(NAMED);
            let mut names: Vec<_> = self.others.iter().take(NAMED).cloned().collect();
            names.extend((more > 0).then(|| format!("{more} more")));
            let names = plain_name(&names.join(", "));
            self.notes.push(format!(
                "Only texts, pictures and PDFs of a folder are read, and no links. Not read: {names}."
            ));
        }
    }
}

const NO_TEXT: &str = "it is no text, picture or PDF";
const PDF: &str = "application/pdf";

/// What a file is, by its first bytes: its name can say anything. `None` for a text, or for something else.
fn media_type(bytes: &[u8]) -> Option<&'static str> {
    let known: [(&[u8], &str); 5] = [
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xFF\xD8\xFF", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"%PDF-", PDF),
    ];
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some("image/webp");
    }
    let found = known.iter().find(|(start, _)| bytes.starts_with(start));
    found.map(|(_, media_type)| *media_type)
}

/// Whether a file of a folder is something for people to read.
fn is_material(name: &str) -> bool {
    let (_, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let ending = ending.to_lowercase();
    WRITTEN.contains(&ending.as_str()) || SHOWN.contains(&ending.as_str())
}

/// The bytes of a file. `None` when there are more than `most`. A device would never end, so only ordinary
/// files are opened.
fn read_bytes(path: &Path, most: usize) -> io::Result<Option<Vec<u8>>> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("it is no ordinary file"));
    }
    let mut bytes = Vec::new();
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    File::open(path)?.take(limit).read_to_end(&mut bytes)?;
    Ok((bytes.len() <= most).then_some(bytes))
}
