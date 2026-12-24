//! `attach_*` commands: files and pictures that belong to a request.

use std::path::{Path, PathBuf};

use base64::prelude::{Engine as _, BASE64_STANDARD};
use lodestone_context::secrets::is_secret;
use lodestone_domain::{AttachedFile, AttachedTo, Material};
use lodestone_git::{Git, Vcs};
use lodestone_inbox::{check_all, gather_files, GatherError};
use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Most files that are proposed after an `@`.
const MAX_FOUND: usize = 8;

/// The files of a request after more were added.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct AttachResult {
    /// All of them.
    pub files: Vec<AttachedFile>,
    /// What the user should know, such as a secret that was hidden.
    pub notes: Vec<String>,
}

fn invalid(error: GatherError) -> AppError {
    AppError::new("invalid", error.to_string())
}

/// What is attached to a request.
#[tauri::command]
pub async fn attach_list(
    state: State<'_, AppState>,
    to: AttachedTo,
) -> AppResult<Vec<AttachedFile>> {
    Ok(state.store.attached(&to).await?)
}

/// Attaches files to a request, with the limits of the Inbox and without the secrets that can be found.
#[tauri::command]
pub async fn attach_files(
    state: State<'_, AppState>,
    to: AttachedTo,
    paths: Vec<String>,
) -> AppResult<AttachResult> {
    attach(&state, &to, paths.into_iter().map(PathBuf::from).collect()).await
}

/// Attaches a picture that was pasted. `data` is in Base64.
#[tauri::command]
pub async fn attach_picture(
    state: State<'_, AppState>,
    to: AttachedTo,
    data: String,
) -> AppResult<AttachResult> {
    let bytes = BASE64_STANDARD.decode(data);
    let bytes = bytes.map_err(|_| AppError::new("invalid", "This picture cannot be read."))?;
    let folder = state.data_dir().join("scratch");
    let path = folder.join(format!("{}.png", lodestone_store::new_id()));
    let failed = |e: std::io::Error| AppError::new("io", format!("The picture was not kept: {e}"));
    std::fs::create_dir_all(&folder).map_err(failed)?;
    std::fs::write(&path, bytes).map_err(failed)?;
    let read = gather_files(std::slice::from_ref(&path)).await;
    let _ = std::fs::remove_file(&path);
    let mut new = read.map_err(invalid)?;
    let count = state.store.attached(&to).await?.len() + 1;
    for part in &mut new.material {
        part.name = format!("Picture {count}.png");
    }
    keep(&state, &to, &new.material, vec![]).await
}

/// [`attach_files`] without the window.
pub async fn attach(
    state: &AppState,
    to: &AttachedTo,
    paths: Vec<PathBuf>,
) -> AppResult<AttachResult> {
    let new = gather_files(&paths).await.map_err(invalid)?;
    keep(state, to, &new.material, new.notes).await
}

async fn keep(
    state: &AppState,
    to: &AttachedTo,
    new: &[Material],
    notes: Vec<String>,
) -> AppResult<AttachResult> {
    let mut all = state.store.attached_material(to).await?;
    all.extend_from_slice(new);
    check_all(&all).map_err(invalid)?;
    state.store.attach(to, new).await?;
    let files = state.store.attached(to).await?;
    Ok(AttachResult { files, notes })
}

/// Takes a file away from a request.
#[tauri::command]
pub async fn attach_remove(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    Ok(state.store.detach(id).await?)
}

/// The files of a project that fit what the user wrote after an `@`, the best first. No file that can hold secrets.
#[tauri::command]
pub async fn project_files_like(
    state: State<'_, AppState>,
    project_id: String,
    words: String,
) -> AppResult<Vec<String>> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let files = Git.files(root, "HEAD").await;
    let files = files.map_err(|e| AppError::new("git", e.to_string()))?;
    Ok(best(files.into_iter().map(|f| f.path), &words))
}

fn best(files: impl Iterator<Item = String>, words: &str) -> Vec<String> {
    let words = words.to_lowercase();
    let mut found: Vec<_> = files
        .filter(|path| !is_secret(path))
        .filter_map(|path| {
            let lower = path.to_lowercase();
            let name = lower.rsplit('/').next().unwrap_or_default();
            let rank = if name.starts_with(&words) {
                0
            } else if name.contains(&words) {
                1
            } else if lower.contains(&words) {
                2
            } else {
                return None;
            };
            Some((rank, path.len(), path))
        })
        .collect();
    found.sort();
    found.truncate(MAX_FOUND);
    found.into_iter().map(|(_, _, path)| path).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_files_after_at_begin_with_those_of_that_name() {
        let all = ["src/rate/mod.rs", "src/rates.rs", ".env.rate", "a.rs"].map(String::from);
        let found = super::best(all.into_iter(), "Rate");
        assert_eq!(found, ["src/rates.rs", "src/rate/mod.rs"]);
    }
}
