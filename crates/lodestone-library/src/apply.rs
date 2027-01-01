//! Writes the library into a project: only what the user has seen, and never without a copy of what was
//! there.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use lodestone_domain::fingerprint::fingerprint;
use lodestone_domain::{InstructionSource, LibraryItem, Project};
use lodestone_files::{at, folder, make_executable, read, write, FileError};
use lodestone_git::{Git, GitError, Vcs};
use lodestone_store::{new_id, now_ms, LibraryApply, Store, StoreError};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::files::Content;
use crate::form::plain;
use crate::look::{look, place, read_file, FileLook, Known, Look};
use crate::merge::FileState;

/// Where the copies stand in a project. Tasks may not touch this folder.
const BACKUPS: [&str; 2] = [".lodestone", "backups"];

/// One at a time: a file and what is known about it change together.
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

/// Why the library could not be applied, compared or undone. The texts are for people.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    /// The user has seen something else.
    #[error("The library or a file changed in the meantime. Look at the changes again.")]
    Changed,
    /// The project's folder is not there.
    #[error("The folder of this project is not there: {0}")]
    NoFolder(String),
    /// There is nothing to undo.
    #[error("There is nothing to undo.")]
    NothingToUndo,
    /// The copy of a file is gone, so nothing was undone.
    #[error("The backup of {0} is gone, so nothing was undone.")]
    NoBackup(String),
    /// A path that is not in the project.
    #[error("{0} is not in this project. Write the path from the project's folder.")]
    Outside(String),
    /// A change cannot be taken into the library.
    #[error("{0}")]
    NotPulled(String),
    /// A source cannot be read, or nothing can be taken from it.
    #[error("{0}")]
    Source(String),
    /// A pack would hold something that must not leave this computer.
    #[error("The pack was not written: there are secrets or private names in it.")]
    Secrets,
    /// There is a pack already.
    #[error("There is a pack already in {0}.")]
    PackExists(String),
    /// A repository could not be copied.
    #[error(transparent)]
    Git(#[from] GitError),
    /// A file could not be read or written.
    #[error(transparent)]
    File(#[from] FileError),
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// What the database says about a file cannot be read.
    #[error("What Lodestone knows about the files of this project cannot be read: {0}")]
    Known(#[from] serde_json::Error),
}

pub(crate) type Result<T> = std::result::Result<T, LibraryError>;

/// Which files are written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    /// Only these, by path. `None` for all of them.
    pub only: Option<Vec<String>>,
    /// Those where the library wins over what somebody else wrote in Lodestone's place.
    pub replace: Vec<String>,
}

/// What came of applying the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The files that changed, by path.
    pub files: Vec<String>,
    /// The folder with the copies, from the project's folder. `None` when nothing was there before.
    pub backup: Option<String>,
}

/// What came of undoing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    /// The files that are as they were, by path.
    pub back: Vec<String>,
    /// Those that somebody changed since. They stay as they are.
    pub left: Vec<String>,
}

/// Files that the tasks of a project do not see, because they start from its last commit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uncommitted {
    /// Not in the last commit as they are now.
    pub files: Vec<String>,
    /// Those of them that git ignores: a plain `git add` leaves them out.
    pub ignored: Vec<String>,
}

/// One changed file, as the database keeps it for undoing.
#[derive(Debug, Serialize, Deserialize)]
struct ChangedFile {
    path: String,
    /// Whether it was there before.
    existed: bool,
    /// Its text afterwards, as a fingerprint. `None` when it is gone.
    after: Option<String>,
    known_before: Option<Content>,
}

/// The library of a workspace in one of its projects.
#[derive(Debug, Clone, Copy)]
pub struct ProjectLibrary<'a> {
    pub(crate) store: &'a Store,
    pub(crate) project: &'a Project,
}

/// What is needed to look at a project.
pub(crate) struct State {
    pub(crate) items: Vec<LibraryItem>,
    pub(crate) order: Vec<InstructionSource>,
    pub(crate) known: Known,
}

impl<'a> ProjectLibrary<'a> {
    /// The library in this project's folder.
    pub fn new(store: &'a Store, project: &'a Project) -> Self {
        Self { store, project }
    }

    fn root(&self) -> &'a Path {
        Path::new(&self.project.root_path)
    }

    /// Compares the folder with the library. What is there already and says the same counts as
    /// Lodestone's from now on: it was committed by somebody else who uses Lodestone, or taken over by hand.
    pub async fn look(&self) -> Result<Look> {
        let _guard = ONE_AT_A_TIME.lock().await;
        Ok(self.look_now().await?.1)
    }

    /// Compares the folder with a library that has these items instead of its own. Its stamp is that of
    /// [`ProjectLibrary::look`] once the library really has them.
    pub async fn look_with(&self, items: &[LibraryItem]) -> Result<Look> {
        let _guard = ONE_AT_A_TIME.lock().await;
        self.require_folder()?;
        let State { order, known, .. } = self.state().await?;
        let project = &self.project.id;
        Ok(look(self.root(), items, &order, project, &known))
    }

    fn require_folder(&self) -> Result<()> {
        match self.root().is_dir() {
            true => Ok(()),
            false => Err(LibraryError::NoFolder(self.project.root_path.clone())),
        }
    }

    pub(crate) async fn look_now(&self) -> Result<(State, Look)> {
        self.require_folder()?;
        let mut state = self.state().await?;
        let look = look(
            self.root(),
            &state.items,
            &state.order,
            &self.project.id,
            &state.known,
        );
        let mut known = state.known.clone();
        known.retain(|path, _| look.files.iter().any(|f| f.path == *path));
        for file in &look.files {
            if file.state == FileState::Same {
                set(&mut known, &file.path, file.known_after.clone());
            }
        }
        if known != state.known {
            self.keep(&known).await?;
            state.known = known;
        }
        Ok((state, look))
    }

    pub(crate) async fn state(&self) -> Result<State> {
        let mut known = Known::new();
        for (path, raw) in self.store.library_files(&self.project.id).await? {
            known.insert(path, serde_json::from_str(&raw)?);
        }
        let workspace = &self.project.workspace_id;
        Ok(State {
            items: self.store.list_library(workspace).await?,
            order: self.store.instruction_order(workspace).await?,
            known,
        })
    }

    async fn keep(&self, known: &Known) -> Result<()> {
        let mut files = BTreeMap::new();
        for (path, content) in known {
            files.insert(path.clone(), serde_json::to_string(content)?);
        }
        Ok(self
            .store
            .set_library_files(&self.project.id, &files)
            .await?)
    }

    /// Whether anything in the project's folder is from the library.
    pub async fn is_applied(&self) -> Result<bool> {
        Ok(!self.store.library_files(&self.project.id).await?.is_empty())
    }

    /// Writes the library into the project. `stamp` is that of the look which the user has seen: when
    /// anything changed since, nothing is written.
    pub async fn apply(&self, stamp: &str, choice: &Choice) -> Result<Applied> {
        let _guard = ONE_AT_A_TIME.lock().await;
        let (state, look) = self.look_now().await?;
        if look.stamp != stamp {
            return Err(LibraryError::Changed);
        }
        let mut known = state.known.clone();
        let mut changes = Vec::new();
        for file in &look.files {
            if choice
                .only
                .as_ref()
                .is_some_and(|only| !only.contains(&file.path))
            {
                continue;
            }
            let (after, ours) = match choice.replace.contains(&file.path) {
                true => (&file.library, &file.known_library),
                false => (&file.after, &file.known_after),
            };
            set(&mut known, &file.path, ours.clone());
            if *after != file.before || file.starts {
                changes.push((file, after.as_deref()));
            }
        }
        if changes.is_empty() {
            self.keep(&known).await?;
            return Ok(Applied {
                files: vec![],
                backup: None,
            });
        }
        let backup = self.note(&changes, &state.known).await?;
        if let Err(e) = self.write_all(&changes) {
            // Nothing is left half done.
            if let Some(apply) = self.store.last_library_apply(&self.project.id).await? {
                self.store.undo_library_apply(&apply, 0).await?;
            }
            return Err(e.into());
        }
        self.keep(&known).await?;
        Ok(Applied {
            files: changes.iter().map(|(f, _)| f.path.clone()).collect(),
            backup: changes
                .iter()
                .any(|(f, _)| f.before.is_some())
                .then_some(backup),
        })
    }

    /// Copies what is there, and then writes down what will change. Gives the folder with the copies.
    async fn note(&self, changes: &[(&FileLook, Option<&str>)], known: &Known) -> Result<String> {
        let now = jiff::ZonedDateTime::now();
        let now = now.strftime("%Y-%m-%d-%H%M%S").to_string();
        let end = new_id();
        // The end of an id is what differs within one second.
        let id = format!("{now}-{}", &end[end.len().saturating_sub(6)..]);
        let names = [BACKUPS[0], BACKUPS[1], &id];
        if let Some(backups) = folder(self.root(), &BACKUPS, true)? {
            // The copies are for the user alone, not for the project's history.
            let ignore = backups.join(".gitignore");
            if read(&ignore)?.is_none() {
                write(&ignore, "*\n")?;
            }
        }
        for (file, _) in changes.iter().filter(|(f, _)| f.before.is_some()) {
            let copy = format!("{}/{}", names.join("/"), file.path);
            let from = place(self.root(), &file.path, false)?;
            let to = place(self.root(), &copy, true)?;
            if let (Some(from), Some(to)) = (from, to) {
                fs::copy(&from, &to).map_err(at(&to))?;
            }
        }
        let changed: Vec<ChangedFile> = changes
            .iter()
            .map(|(file, after)| ChangedFile {
                path: file.path.clone(),
                existed: file.before.is_some(),
                after: after.map(fingerprint),
                known_before: known.get(&file.path).cloned(),
            })
            .collect();
        let apply = LibraryApply {
            id,
            project_id: self.project.id.clone(),
            files: serde_json::to_string(&changed)?,
            created_at: now_ms(),
        };
        self.store.add_library_apply(&apply, changes.len()).await?;
        Ok(format!("{}/{}", BACKUPS.join("/"), apply.id))
    }

    /// Writes every file. When one fails, those before it get their old text again.
    fn write_all(
        &self,
        changes: &[(&FileLook, Option<&str>)],
    ) -> std::result::Result<(), FileError> {
        for (n, (file, after)) in changes.iter().enumerate() {
            let Err(e) = self.put(&file.path, *after) else {
                if file.executable && after.is_some() {
                    self.let_start(&file.path);
                }
                continue;
            };
            for (file, _) in &changes[..n] {
                if let Err(e) = self.put(&file.path, file.before.as_deref()) {
                    tracing::error!(error = %e, "a file was not put back");
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Makes a file a program. Some disks cannot keep that, and the text is right without it.
    fn let_start(&self, path: &str) {
        let done = place(self.root(), path, false).and_then(|p| match p {
            Some(path) => make_executable(&path),
            None => Ok(()),
        });
        if let Err(e) = done {
            tracing::warn!(error = %e, "a file cannot be started as a program");
        }
    }

    /// Writes a file, or takes it away together with the folders that are empty then.
    fn put(&self, path: &str, text: Option<&str>) -> std::result::Result<(), FileError> {
        let Some(file) = place(self.root(), path, text.is_some())? else {
            return Ok(());
        };
        if let Some(text) = text {
            return write(&file, text);
        }
        match fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(at(&file)(e)),
            _ => {}
        }
        let above = file.ancestors().skip(1);
        for folder in above.take_while(|folder| *folder != self.root()) {
            // Fails when something is in it, and that is right.
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
        Ok(())
    }

    /// When the library was applied the last time, if that can be undone.
    pub async fn last_apply(&self) -> Result<Option<LibraryApply>> {
        Ok(self.store.last_library_apply(&self.project.id).await?)
    }

    /// Puts back the files as they were before the library was applied the last time. `id` is what the
    /// user has seen. A file that somebody changed since stays.
    pub async fn undo(&self, id: &str) -> Result<Undone> {
        let _guard = ONE_AT_A_TIME.lock().await;
        let last = self.store.last_library_apply(&self.project.id).await?;
        let Some(last) = last.filter(|last| last.id == id) else {
            return Err(LibraryError::NothingToUndo);
        };
        let changed: Vec<ChangedFile> = serde_json::from_str(&last.files)?;
        let mut back = Vec::new();
        let mut left = Vec::new();
        for file in changed {
            let now = read_file(self.root(), &file.path)?;
            if now.as_deref().map(fingerprint) != file.after {
                left.push(file.path);
                continue;
            }
            let copy = format!("{}/{id}/{}", BACKUPS.join("/"), file.path);
            let before = read_file(self.root(), &copy)?;
            if before.is_none() && file.existed {
                return Err(LibraryError::NoBackup(file.path));
            }
            back.push((file, copy, before));
        }
        let mut known = self.state().await?.known;
        self.put_back(&back)?;
        for (file, ..) in &back {
            set(&mut known, &file.path, file.known_before.clone());
        }
        self.keep(&known).await?;
        self.store.undo_library_apply(&last, back.len()).await?;
        Ok(Undone {
            back: back.into_iter().map(|(file, ..)| file.path).collect(),
            left,
        })
    }

    /// Writes the copies back. When one fails, those before it become again what they were a moment ago.
    fn put_back(
        &self,
        back: &[(ChangedFile, String, Option<String>)],
    ) -> std::result::Result<(), FileError> {
        let mut done = Vec::new();
        for (file, copy, before) in back {
            let now = read_file(self.root(), &file.path)?;
            let mode = place(self.root(), &file.path, false)?
                .and_then(|p| fs::metadata(p).ok())
                .map(|m| m.permissions());
            done.push((&file.path, now, mode));
            let one = self
                .put(&file.path, before.as_deref())
                .and_then(|()| self.permit_as(&file.path, copy));
            let Err(e) = one else { continue };
            for (path, now, mode) in done {
                let again = self.put(path, now.as_deref()).and_then(|()| {
                    let place = place(self.root(), path, false)?.filter(|p| p.exists());
                    match (place, mode) {
                        (Some(p), Some(mode)) => fs::set_permissions(&p, mode).map_err(at(&p)),
                        _ => Ok(()),
                    }
                });
                if let Err(e) = again {
                    tracing::error!(error = %e, "a file was not put back");
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Lets the same people read a file as its copy. A file that was gone is a new one now.
    fn permit_as(&self, path: &str, copy: &str) -> std::result::Result<(), FileError> {
        let (Some(file), Some(copy)) = (
            place(self.root(), path, false)?,
            place(self.root(), copy, false)?,
        ) else {
            return Ok(());
        };
        if !copy.exists() {
            return Ok(());
        }
        let permissions = fs::metadata(&copy).map_err(at(&copy))?.permissions();
        fs::set_permissions(&file, permissions).map_err(at(&file))
    }

    /// Which files of the library, or of the last apply, are not in the last commit. The tasks of the
    /// project start from there. `None` when the project has no commit of its own.
    pub async fn uncommitted(&self, files: &[FileLook]) -> Result<Option<Uncommitted>> {
        let mut paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        if let Some(last) = self.last_apply().await? {
            let changed: Vec<ChangedFile> = serde_json::from_str(&last.files)?;
            paths.extend(changed.into_iter().map(|c| c.path));
        }
        paths.sort();
        paths.dedup();
        match self.compare_with_commit(&paths).await {
            Ok(found) => Ok(Some(found)),
            Err(e) => {
                tracing::debug!(error = %e, "the files are not compared with a commit");
                Ok(None)
            }
        }
    }

    async fn compare_with_commit(
        &self,
        paths: &[String],
    ) -> std::result::Result<Uncommitted, GitError> {
        let mut committed = Git.files(self.root(), "HEAD").await?;
        committed.retain(|file| paths.contains(&file.path));
        let ids: Vec<String> = committed.iter().map(|f| f.id.clone()).collect();
        let texts = Git
            .texts(self.root(), &ids, lodestone_files::MAX_BYTES)
            .await?;
        let texts: BTreeMap<&str, Option<&String>> = committed
            .iter()
            .map(|f| f.path.as_str())
            .zip(texts.iter().map(Option::as_ref))
            .collect();
        let is_other = |path: &&String| {
            // Git may keep the ends of lines in another way.
            let now = read_file(self.root(), path).ok().flatten();
            let then = texts.get(path.as_str()).copied().flatten();
            now.as_deref().map(plain) != then.map(|text| plain(text))
        };
        let files: Vec<String> = paths.iter().filter(is_other).cloned().collect();
        let ignored = Git.ignored_of(self.root(), &files).await?;
        Ok(Uncommitted { files, ignored })
    }
}

fn set(known: &mut Known, path: &str, content: Option<Content>) {
    match content {
        Some(content) => known.insert(path.to_owned(), content),
        None => known.remove(path),
    };
}
