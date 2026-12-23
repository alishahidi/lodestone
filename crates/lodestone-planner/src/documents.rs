//! The plan's files in a project: `.lodestone/docs/`.
//!
//! The file on disk is what counts, because a person or another program may edit it. The database
//! keeps every version. So a file is always looked at first: a text the database does not know
//! becomes a version of its own before anything else is written.

use std::fs;
use std::path::{Path, PathBuf};

use lodestone_domain::library::slug;
use lodestone_domain::{Document, DocumentKind, Id, JobSize, PlanDraft, Project, Task};
use lodestone_files::{self as files, FileError};
use lodestone_store::{new_id, NewDocument, Store, StoreError};
use tokio::sync::Mutex;

/// Folders below the project, from the outside in.
const FOLDERS: [&str; 2] = [".lodestone", "docs"];

/// The folder of what research found out.
const RESEARCH_FOLDERS: [&str; 3] = [".lodestone", "docs", "research"];

/// Most characters of a title in the name of a file.
const MAX_SLUG: usize = 50;

/// How many names are tried for a new file, when others have the first ones.
const NAMES: u32 = 100;

/// The documents a person reads and edits, in the order they are shown.
pub const TEXTS: [DocumentKind; 3] = [
    DocumentKind::Rules,
    DocumentKind::Prd,
    DocumentKind::Architecture,
];

/// One reader or writer at a time. A file and its version in the database change together: without
/// this, a reader could note an old text as the newest, and two saves could both be accepted.
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

/// Why a document could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum DocumentError {
    /// It changed on disk or in the app since the caller read it.
    #[error("{name} has changed since you began to edit it.")]
    Changed {
        /// File name.
        name: String,
    },
    /// This document is not one of what research found out.
    #[error("There is no document of research at {0}.")]
    NotResearch(String),
    /// This kind has no file in the plan.
    #[error("The plan has no document of the kind {0}.")]
    NotInPlan(DocumentKind),
    /// A large plan is made from its documents, and one of them is gone.
    #[error("{name} is missing. Bring it back, or write the documents again.")]
    Missing {
        /// File name.
        name: &'static str,
    },
    /// A large plan is made from its documents, and they belong to no or to another request.
    #[error("The documents are not written for this request yet.")]
    NotWritten,
    /// The file could not be read or written.
    #[error(transparent)]
    File(#[from] FileError),
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

type Result<T> = std::result::Result<T, DocumentError>;

/// A document and what its file holds now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenDocument {
    /// Its record, at the version of the file.
    pub document: Document,
    /// The text, or `None` when the file was deleted.
    pub content: Option<String>,
}

/// File name of a document of the plan.
pub fn file_name(kind: DocumentKind) -> Result<&'static str> {
    match kind {
        DocumentKind::Rules => Ok("RULES.md"),
        DocumentKind::Prd => Ok("PRD.md"),
        DocumentKind::Architecture => Ok("ARCHITECTURE.md"),
        DocumentKind::Roadmap => Ok("roadmap.json"),
        other => Err(DocumentError::NotInPlan(other)),
    }
}

/// Where a document stands in its project.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    kind: DocumentKind,
    folders: &'static [&'static str],
    name: String,
}

impl Place {
    /// A document of the plan.
    fn of(kind: DocumentKind) -> Result<Self> {
        Ok(Self {
            kind,
            folders: &FOLDERS,
            name: file_name(kind)?.to_owned(),
        })
    }

    /// A new document of research.
    fn research(name: String) -> Self {
        Self {
            kind: DocumentKind::Research,
            folders: &RESEARCH_FOLDERS,
            name,
        }
    }

    /// The place of a document of research that is known already.
    fn of_research(document: &Document) -> Result<Self> {
        let wrong = || DocumentError::NotResearch(document.path.clone());
        let name = document.path.rsplit('/').next().unwrap_or_default();
        let place = Self::research(name.to_owned());
        let is_right = document.kind == DocumentKind::Research && place.path() == document.path;
        is_right.then_some(place).ok_or_else(wrong)
    }

    /// Relative to the project.
    fn path(&self) -> String {
        format!("{}/{}", self.folders.join("/"), self.name)
    }
}

/// The plan's documents of one project.
#[derive(Debug, Clone, Copy)]
pub struct Documents<'a> {
    store: &'a Store,
    project: &'a Project,
}

impl<'a> Documents<'a> {
    /// The documents in this project's folder.
    pub fn new(store: &'a Store, project: &'a Project) -> Self {
        Self { store, project }
    }

    /// Reads a document. `None` when there never was one.
    pub async fn open(&self, kind: DocumentKind) -> Result<Option<OpenDocument>> {
        let _guard = ONE_AT_A_TIME.lock().await;
        self.open_now(&Place::of(kind)?).await
    }

    /// What research found out in this project, the oldest first, as its files are now. Each has the id of the task it
    /// comes from, when that is still there. One that cannot be read is left out.
    pub async fn research(&self) -> Result<Vec<(OpenDocument, Option<Id>)>> {
        let known = self.store.research_documents(&self.project.id).await?;
        let _guard = ONE_AT_A_TIME.lock().await;
        let mut all = Vec::with_capacity(known.len());
        for (document, task_id) in known {
            let open = match Place::of_research(&document) {
                Ok(place) => self.open_now(&place).await,
                Err(e) => Err(e),
            };
            match open {
                Ok(open) => all.extend(open.map(|open| (open, task_id))),
                Err(DocumentError::Store(e)) => return Err(e.into()),
                Err(e) => {
                    tracing::warn!(path = document.path, error = %e, "a document of research was left out");
                }
            }
        }
        Ok(all)
    }

    /// Makes a document of what a research task found out, or a new version of the one it has. When a person changed that
    /// one, their text stays and the new one is in the history.
    pub async fn put_research(&self, task: &Task, text: &str) -> Result<Document> {
        let known = self.store.research_documents(&self.project.id).await?;
        let own = known
            .into_iter()
            .find(|(_, t)| t.as_ref() == Some(&task.id));
        let _guard = ONE_AT_A_TIME.lock().await;
        if let Some((document, _)) = own {
            let place = Place::of_research(&document)?;
            let versions = self.store.list_document_versions(&document.id).await?;
            let is_known = versions.iter().any(|v| v.content == text);
            let theirs = self.open_now(&place).await?.and_then(|d| d.content);
            if is_known && theirs.is_some() {
                return Ok(self.store.get_document(&document.id).await?);
            }
            let published = versions.iter().min_by_key(|v| v.version);
            let is_theirs = |now: &String| published.is_some_and(|v| v.content != *now);
            if let Some(theirs) = theirs.filter(is_theirs) {
                self.record(&place, text).await?;
                // The latest version is always the one on disk.
                return self.record(&place, &theirs).await;
            }
            self.write(&place, text)?;
            return self.record(&place, text).await;
        }
        let place = self.free_place(task, text)?;
        self.write(&place, text)?;
        let document = self.record(&place, text).await?;
        self.store.link_research(&document.id, &task.id).await?;
        Ok(document)
    }

    /// Saves a person's text of a document of research, as [`Documents::save`] does.
    pub async fn save_research(&self, id: &str, text: &str, version: i64) -> Result<Document> {
        let place = self.research_place(id).await?;
        self.save_at(&place, text, version).await
    }

    /// The place of a document of research of this project.
    async fn research_place(&self, id: &str) -> Result<Place> {
        let document = self.store.get_document(id).await?;
        if document.project_id != self.project.id {
            return Err(DocumentError::NotResearch(document.path));
        }
        Place::of_research(&document)
    }

    /// A name for the result of a task that no file has yet: somebody's own file is never written over. One that holds just
    /// this text is what was left when Lodestone was closed in the middle.
    fn free_place(&self, task: &Task, text: &str) -> Result<Place> {
        let title = slug(&task.title);
        let mut short: String = title.chars().take(MAX_SLUG).collect();
        // Whole words only.
        if short.len() < title.len() && !title[short.len()..].starts_with('-') {
            short.truncate(short.rfind('-').unwrap_or(short.len()));
        }
        let base = format!("{}-{}", task.key, short);
        let base = base.trim_end_matches('-');
        let folder = self.folder(&RESEARCH_FOLDERS, true)?;
        let is_free = |name: &String| {
            let taken = |folder: &PathBuf| {
                let file = folder.join(name);
                let is_ours = |m: &fs::Metadata| {
                    m.is_file() && fs::read(&file).is_ok_and(|b| b == text.as_bytes())
                };
                file.symlink_metadata().is_ok_and(|m| !is_ours(&m))
            };
            !folder.as_ref().is_some_and(taken)
        };
        let names = (1..=NAMES).map(|n| match n {
            1 => format!("{base}.md"),
            n => format!("{base}-{n}.md"),
        });
        let name = names.into_iter().find(is_free);
        // Nobody has a hundred files of one name. Its own id is never taken.
        let name = name.unwrap_or_else(|| format!("{}.md", task.id));
        Ok(Place::research(name))
    }

    /// The texts that a plan of `draft` is made from, `None` for one that is not there. A large
    /// plan needs all of them. The goal of an earlier request is left out.
    pub(crate) async fn texts_for(
        &self,
        draft: &PlanDraft,
    ) -> Result<Vec<(DocumentKind, Option<String>)>> {
        let mut texts = Vec::new();
        for kind in TEXTS {
            let text = self.open(kind).await?.and_then(|d| d.content);
            texts.push((kind, text));
        }
        if draft.size == JobSize::Large {
            if draft.documents_at.is_none() {
                return Err(DocumentError::NotWritten);
            }
            if let Some((kind, _)) = texts.iter().find(|(_, text)| text.is_none()) {
                let name = file_name(*kind)?;
                return Err(DocumentError::Missing { name });
            }
        }
        if draft.documents_at.is_none() {
            texts.retain(|(kind, _)| *kind != DocumentKind::Prd);
        }
        Ok(texts)
    }

    /// Makes the folder and tries to write there, before a run spends tokens on a text for it.
    pub(crate) fn prepare(&self) -> Result<()> {
        let Some(folder) = self.folder(&FOLDERS, true)? else {
            return Ok(());
        };
        let probe = folder.join(format!(".{}", new_id()));
        fs::write(&probe, "")
            .and_then(|()| fs::remove_file(&probe))
            .map_err(files::at(&folder))?;
        Ok(())
    }

    /// [`Documents::open`] for a caller that holds the lock.
    async fn open_now(&self, place: &Place) -> Result<Option<OpenDocument>> {
        if let Some(text) = self.read(place)? {
            let document = self.record(place, &text).await?;
            let content = Some(text);
            return Ok(Some(OpenDocument { document, content }));
        }
        let path = place.path();
        let known = self.store.list_documents(&self.project.id).await?;
        let document = known.into_iter().find(|d| d.path == path);
        Ok(document.map(|document| OpenDocument {
            document,
            content: None,
        }))
    }

    /// Saves a person's text, if the document is still at the version they started from.
    pub async fn save(&self, kind: DocumentKind, text: &str, version: i64) -> Result<Document> {
        self.save_at(&Place::of(kind)?, text, version).await
    }

    async fn save_at(&self, place: &Place, text: &str, version: i64) -> Result<Document> {
        let _guard = ONE_AT_A_TIME.lock().await;
        let now = self.open_now(place).await?;
        if now.map_or(0, |d| d.document.version) != version {
            let name = place.name.clone();
            return Err(DocumentError::Changed { name });
        }
        self.write(place, text)?;
        self.record(place, text).await
    }

    /// Writes what Claude Code made out of `seen`, the text before the run. False when a person
    /// changed the file during the run: then theirs stays, and the new text is only in the history.
    pub async fn replace(
        &self,
        kind: DocumentKind,
        text: &str,
        seen: Option<&str>,
    ) -> Result<bool> {
        let _guard = ONE_AT_A_TIME.lock().await;
        let place = &Place::of(kind)?;
        let now = self.open_now(place).await?.and_then(|d| d.content);
        match now {
            Some(theirs) if Some(theirs.as_str()) != seen => {
                self.record(place, text).await?;
                // The latest version is always the one on disk.
                self.record(place, &theirs).await?;
                Ok(false)
            }
            _ => {
                self.write(place, text)?;
                self.record(place, text).await?;
                Ok(true)
            }
        }
    }

    /// Writes the roadmap Claude Code made. A text changed during the run is only in the history: it
    /// was a plan for something else, and must never be taken for this one.
    pub(crate) async fn put_roadmap(&self, text: &str) -> Result<()> {
        let place = &Place::of(DocumentKind::Roadmap)?;
        let _guard = ONE_AT_A_TIME.lock().await;
        self.open_now(place).await?;
        self.write(place, text)?;
        self.record(place, text).await?;
        Ok(())
    }

    async fn record(&self, place: &Place, text: &str) -> Result<Document> {
        let input = NewDocument {
            project_id: self.project.id.clone(),
            kind: place.kind,
            path: place.path(),
        };
        Ok(self.store.save_document_version(&input, text).await?)
    }

    fn read(&self, place: &Place) -> Result<Option<String>> {
        let Some(folder) = self.folder(place.folders, false)? else {
            return Ok(None);
        };
        Ok(files::read(&folder.join(&place.name))?)
    }

    fn write(&self, place: &Place, text: &str) -> Result<()> {
        if let Some(folder) = self.folder(place.folders, true)? {
            files::write(&folder.join(&place.name), text)?;
        }
        Ok(())
    }

    /// A folder of documents, made when `create`. `None` when it is not there.
    fn folder(&self, names: &[&str], create: bool) -> Result<Option<PathBuf>> {
        let root = Path::new(&self.project.root_path);
        Ok(files::folder(root, names, create)?)
    }
}
