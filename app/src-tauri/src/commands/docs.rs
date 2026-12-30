//! `doc_*` commands: every Markdown file of a project in one place. The files are the user's own and stay where they are. Nothing
//! is kept in the database, so an editor and git see the same text.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};

use lodestone_files as files;
use lodestone_git::Git;
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};

use super::branches::invalid;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Most documents that are listed.
const MOST: usize = 2000;
/// Where Lodestone keeps its own documents, also when git ignores that folder.
const OWN: [&[&str]; 3] = [
    &[".lodestone", "docs"],
    &[".lodestone", "docs", "research"],
    &[".lodestone", "layouts"],
];

/// One document of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct DocFile {
    /// Its path in the project, with `/` between the folders.
    pub path: String,
    /// Its first heading, or the name of the file.
    pub title: String,
    /// When it was changed, in milliseconds. `None` when the computer does not say.
    pub changed_at: Option<i64>,
}

/// A document with its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct DocText {
    /// Its path in the project.
    pub path: String,
    /// The text.
    pub text: String,
    /// Says which text this is, so that saving never takes the place of a newer one.
    pub stamp: String,
}

pub(super) fn stamp_of(text: &str) -> String {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The first heading of a text.
fn title_of(path: &str, text: &str) -> String {
    let heading = text.lines().take(60).find_map(|l| l.strip_prefix("# "));
    let name = path.rsplit('/').next().unwrap_or(path);
    let title = heading.map(str::trim).filter(|t| !t.is_empty());
    title.unwrap_or(name).to_owned()
}

/// Every Markdown file of a project that git does not ignore, and those of Lodestone, by path.
#[tauri::command]
pub async fn doc_list(state: State<'_, AppState>, project_id: String) -> AppResult<Vec<DocFile>> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let mut places = OWN.to_vec();
    let mut paths = match Git.markdown_files(root).await {
        Ok(paths) => paths,
        Err(e) => {
            // Without git there is still what stands at the top of the folder.
            tracing::debug!(error = %e, "git does not list the documents");
            places.push(&[]);
            Vec::new()
        }
    };
    for names in places {
        let Some(folder) = files::folder(root, names, false)? else {
            continue;
        };
        let entries = std::fs::read_dir(&folder).map_err(files::at(&folder))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".md") {
                let parts: Vec<&str> = names.iter().copied().chain([name.as_str()]).collect();
                paths.push(parts.join("/"));
            }
        }
    }
    paths.sort();
    paths.dedup();
    let found = paths.into_iter().filter_map(|path| {
        let file = root.join(&path);
        // One that is a link, too large or gone is no document here.
        let text = files::read(&file).ok()??;
        let changed = file.metadata().and_then(|m| m.modified()).ok();
        let changed = changed.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        Some(DocFile {
            title: title_of(&path, &text),
            path,
            changed_at: changed.and_then(|t| i64::try_from(t.as_millis()).ok()),
        })
    });
    Ok(found.take(MOST).collect())
}

/// The folders and the name of a path that a document can have. Fails with a sentence for the user.
fn parts_of(path: &str) -> AppResult<Vec<&str>> {
    let parts: Option<Vec<&str>> = Path::new(path)
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let parts = parts.filter(|p| !p.is_empty() && p[0] != ".git");
    let parts =
        parts.ok_or_else(|| invalid("Write a path inside the project, such as docs/pay.md."))?;
    match path.ends_with(".md") {
        true => Ok(parts),
        false => Err(invalid("The name of a document ends with .md.")),
    }
}

/// The text of a document.
#[tauri::command]
pub async fn doc_read(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> AppResult<DocText> {
    let project = state.store.get_project(&project_id).await?;
    let parts = parts_of(&path)?;
    let (name, folders) = parts.split_last().unwrap_or((&"", &[]));
    let folder = files::folder(Path::new(&project.root_path), folders, false)?;
    let text = match folder {
        Some(folder) => files::read(&folder.join(name))?,
        None => None,
    };
    let text =
        text.ok_or_else(|| AppError::new("not_found", format!("{path} is not there any more.")))?;
    Ok(DocText {
        stamp: stamp_of(&text),
        path,
        text,
    })
}

/// Saves a document. `stamp` is of the text that the user began with, and `None` for a new one.
#[tauri::command]
pub async fn doc_save(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    text: String,
    stamp: Option<String>,
) -> AppResult<DocText> {
    let project = state.store.get_project(&project_id).await?;
    let parts = parts_of(&path)?;
    let (name, folders) = parts.split_last().unwrap_or((&"", &[]));
    let folder = files::folder(Path::new(&project.root_path), folders, true)?;
    let folder = folder.ok_or_else(|| invalid("The folder could not be made."))?;
    let file = folder.join(name);
    let before = files::read(&file)?.map(|t| stamp_of(&t));
    if before != stamp {
        let why = match stamp {
            None => format!("There is a document {path} already. Choose another name."),
            Some(_) => format!("{path} has changed since you began to edit it."),
        };
        return Err(AppError::new("changed", why));
    }
    files::write(&file, &text)?;
    Ok(DocText {
        stamp: stamp_of(&text),
        path,
        text,
    })
}

/// Writes a copy of a document into the user's folder for downloads, and says where it is.
#[tauri::command]
pub async fn doc_export(app: AppHandle, name: String, text: String) -> AppResult<String> {
    let folder = app.path().download_dir().map_err(|e| {
        AppError::new("file", "Your folder for downloads was not found.")
            .with_details(e.to_string())
    })?;
    let path = export_to(&folder, &name, &text)?;
    Ok(path.display().to_string())
}

/// [`doc_export`] into any folder. A file that is there already stays: the new one gets a number.
pub fn export_to(folder: &Path, name: &str, text: &str) -> AppResult<PathBuf> {
    let bad = || invalid("This name cannot be used for a file.");
    let (stem, ending) = name.rsplit_once('.').ok_or_else(bad)?;
    let is_name = !stem.is_empty() && !stem.starts_with('.') && !name.contains(['/', '\\', '\0']);
    if !is_name || !matches!(ending, "md" | "html") {
        return Err(bad());
    }
    std::fs::create_dir_all(folder).map_err(files::at(folder))?;
    let numbered = (2..100).map(|n| format!("{stem} ({n}).{ending}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    let free = names.find(|n| folder.join(n).symlink_metadata().is_err());
    let path = folder.join(free.ok_or_else(bad)?);
    files::write(&path, text)?;
    Ok(path)
}

/// Opens the print dialog of the desktop for what the window shows for paper. "Print to file" makes a PDF there.
#[tauri::command]
pub async fn doc_print(window: WebviewWindow) -> AppResult<()> {
    window.print().map_err(|e| {
        AppError::new("internal", "The print dialog did not open.").with_details(e.to_string())
    })
}
