//! The plan's files in a project: `.lodestone/docs/`.
//!
//! The file on disk is what counts, because a person or another program may edit it. The database
//! keeps every version. So a file is always looked at first: a text the database does not know
//! becomes a version of its own before anything else is written.

use std::fs;
use std::path::{Path, PathBuf};

use lodestone_domain::{Document, DocumentKind, JobSize, PlanDraft, Project};
use lodestone_store::{new_id, NewDocument, Store, StoreError};
use tokio::sync::Mutex;

use crate::files::{self, FileError};

/// Folders below the project, from the outside in.
const FOLDERS: [&str; 2] = [".lodestone", "docs"];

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
        name: &'static str,
    },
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
        self.open_now(kind).await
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
        let Some(folder) = self.folder(true)? else {
            return Ok(());
        };
        let probe = folder.join(format!(".{}", new_id()));
        fs::write(&probe, "")
            .and_then(|()| fs::remove_file(&probe))
            .map_err(files::at(&folder))?;
        Ok(())
    }

    /// [`Documents::open`] for a caller that holds the lock.
    async fn open_now(&self, kind: DocumentKind) -> Result<Option<OpenDocument>> {
        if let Some(text) = self.read(kind)? {
            let document = self.record(kind, &text).await?;
            let content = Some(text);
            return Ok(Some(OpenDocument { document, content }));
        }
        let path = relative_path(kind)?;
        let known = self.store.list_documents(&self.project.id).await?;
        let document = known.into_iter().find(|d| d.path == path);
        Ok(document.map(|document| OpenDocument {
            document,
            content: None,
        }))
    }

    /// Saves a person's text, if the document is still at the version they started from.
    pub async fn save(&self, kind: DocumentKind, text: &str, version: i64) -> Result<Document> {
        let _guard = ONE_AT_A_TIME.lock().await;
        let now = self.open_now(kind).await?;
        if now.map_or(0, |d| d.document.version) != version {
            let name = file_name(kind)?;
            return Err(DocumentError::Changed { name });
        }
        self.write(kind, text)?;
        self.record(kind, text).await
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
        let now = self.open_now(kind).await?.and_then(|d| d.content);
        match now {
            Some(theirs) if Some(theirs.as_str()) != seen => {
                self.record(kind, text).await?;
                // The latest version is always the one on disk.
                self.record(kind, &theirs).await?;
                Ok(false)
            }
            _ => {
                self.write(kind, text)?;
                self.record(kind, text).await?;
                Ok(true)
            }
        }
    }

    /// Writes the roadmap Claude Code made. A text changed during the run is only in the history: it
    /// was a plan for something else, and must never be taken for this one.
    pub(crate) async fn put_roadmap(&self, text: &str) -> Result<()> {
        let kind = DocumentKind::Roadmap;
        let _guard = ONE_AT_A_TIME.lock().await;
        self.open_now(kind).await?;
        self.write(kind, text)?;
        self.record(kind, text).await?;
        Ok(())
    }

    async fn record(&self, kind: DocumentKind, text: &str) -> Result<Document> {
        let input = NewDocument {
            project_id: self.project.id.clone(),
            kind,
            path: relative_path(kind)?,
        };
        Ok(self.store.save_document_version(&input, text).await?)
    }

    fn read(&self, kind: DocumentKind) -> Result<Option<String>> {
        let Some(folder) = self.folder(false)? else {
            return Ok(None);
        };
        Ok(files::read(&folder.join(file_name(kind)?))?)
    }

    /// Writes next to the file and then renames, so a crash never leaves half a document.
    fn write(&self, kind: DocumentKind, text: &str) -> Result<()> {
        let name = file_name(kind)?;
        let Some(folder) = self.folder(true)? else {
            return Ok(());
        };
        let half = folder.join(format!(".{name}.{}", new_id()));
        let path = folder.join(name);
        files::check_size(&path, text.len() as u64)?;
        let written = fs::write(&half, text).and_then(|()| fs::rename(&half, &path));
        written.map_err(|source| {
            // The error to report is the first one.
            let _ = fs::remove_file(&half);
            files::at(&path)(source).into()
        })
    }

    /// The folder of the documents, made when `create`. `None` when it is not there.
    fn folder(&self, create: bool) -> Result<Option<PathBuf>> {
        let root = Path::new(&self.project.root_path);
        Ok(files::folder(root, &FOLDERS, create)?)
    }
}

fn relative_path(kind: DocumentKind) -> Result<String> {
    Ok(format!("{}/{}", FOLDERS.join("/"), file_name(kind)?))
}
