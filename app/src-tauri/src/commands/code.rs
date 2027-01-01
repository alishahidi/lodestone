//! `code_*` commands: the files in the user's own folder. The window reads them, writes what the user typed or agreed to, and takes
//! one changed part back. What was there before keeps a name in git, so each of these can be undone.

use std::path::{Path, PathBuf};

use lodestone_context::secrets::{is_secret, mask};
use lodestone_domain::code::{LinesAnswer, NotesAnswer};
use lodestone_domain::Project;
use lodestone_files as files;
use lodestone_git::{ChangeKind, Git, Part};
use lodestone_orchestrator::facts::without_secrets;
use lodestone_planner::run::PlanningEvent;
use serde::{Deserialize, Serialize};
use tauri::State;

use super::branches::{invalid, planner, require_trust};
use super::by_hand::open_commands;
use super::docs::stamp_of;
use crate::active_runs::{Job, RunTicket};
use crate::error::{AppError, AppResult};
use crate::open_with::open_file;
use crate::state::AppState;

/// Most files that are listed.
const MOST: usize = 50_000;
/// Most commits that are drawn.
const MOST_COMMITS: u32 = 300;
/// So many lines before and after the chosen ones are told.
const AROUND: usize = 400;
/// Most characters of a change that are told for a look at it.
const MAX_TOLD: usize = 120_000;

/// The files of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct CodeFiles {
    /// Their paths, with `/` between the folders.
    pub paths: Vec<String>,
    /// There are more.
    pub cut: bool,
}

/// One file with its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct CodeText {
    /// Its path in the project.
    pub path: String,
    /// The text.
    pub text: String,
    /// Says which text this is, so that saving never takes the place of a newer one.
    pub stamp: String,
    /// It may hold secrets by its name, so the window writes nothing of it anywhere else.
    pub is_secret: bool,
}

/// A file after it was written, and the way back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct Written {
    /// Says which text is there now. `None` when the file is gone.
    pub stamp: Option<String>,
    /// By this git has the text of before. `None` when there was no file.
    pub kept: Option<String>,
}

/// Lines that were changed together, counted as in a patch without lines around them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, specta::Type)]
pub struct CodePart {
    /// The first line of before, or the line before it when there was none.
    pub old_from: u32,
    /// How many there were.
    pub old_lines: u32,
    /// The first line of now, or the line before it when there is none.
    pub new_from: u32,
    /// How many there are.
    pub new_lines: u32,
}

/// One commit of the picture of all branches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct HistoryRow {
    /// Its name in git.
    pub id: String,
    /// The commits it was made on: two for a merge.
    pub parents: Vec<String>,
    /// Who made it.
    pub author: String,
    /// When, in milliseconds.
    pub made_at: i64,
    /// The first line of its message.
    pub subject: String,
    /// The branches that end here.
    pub branches: Vec<String>,
}

/// The file at a path of the project. No folder on the way may be a link. `None` when a folder is not there.
fn file_of(project: &Project, path: &str, create: bool) -> AppResult<Option<PathBuf>> {
    let parts: Vec<&str> = path.split('/').collect();
    let is_fine = |p: &&str| {
        !matches!(*p, "" | "." | "..")
            && !p.eq_ignore_ascii_case(".git")
            && !p.contains(['\\', '\0'])
    };
    if !parts.iter().all(is_fine) {
        return Err(invalid("This is no path of a file in the project."));
    }
    let (name, folders) = parts.split_last().unwrap_or((&"", &[]));
    let folder = files::folder(Path::new(&project.root_path), folders, create)?;
    Ok(folder.map(|f| f.join(name)))
}

fn read(project: &Project, path: &str) -> AppResult<Option<String>> {
    match file_of(project, path, false)? {
        Some(file) => Ok(files::read(&file)?),
        None => Ok(None),
    }
}

fn changed(path: &str) -> AppError {
    let why =
        format!("{path} changed on the disk meanwhile. Nothing was written. Look at it again.");
    AppError::new("changed", why)
}

/// Every file of a project that git does not ignore.
#[tauri::command]
pub async fn code_files(state: State<'_, AppState>, project_id: String) -> AppResult<CodeFiles> {
    let project = state.store.get_project(&project_id).await?;
    let mut paths = Git.all_files(Path::new(&project.root_path)).await?;
    let cut = paths.len() > MOST;
    paths.truncate(MOST);
    Ok(CodeFiles { paths, cut })
}

/// The text of one file.
#[tauri::command]
pub async fn code_read(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> AppResult<CodeText> {
    let project = state.store.get_project(&project_id).await?;
    let text = read(&project, &path)?;
    let text =
        text.ok_or_else(|| AppError::new("not_found", format!("{path} is not there any more.")))?;
    Ok(CodeText {
        stamp: stamp_of(&text),
        is_secret: is_secret(&path),
        path,
        text,
    })
}

/// Saves what the user typed into a file that is there. `stamp` is of the text that they began with.
#[tauri::command]
pub async fn code_save(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    text: String,
    stamp: String,
) -> AppResult<Written> {
    let project = state.store.get_project(&project_id).await?;
    let before = read(&project, &path)?.filter(|t| stamp_of(t) == stamp);
    let before = before.ok_or_else(|| changed(&path))?;
    let kept = keep(&project, &path, &before).await?;
    write_over(&project, &path, Some(&stamp), &text)?;
    Ok(Written {
        stamp: Some(stamp_of(&text)),
        kept,
    })
}

/// Keeps what is in a file now. A file that may hold secrets is refused: a secret must not come into git.
async fn keep(project: &Project, path: &str, text: &str) -> AppResult<Option<String>> {
    if is_secret(path) {
        return Err(invalid(format!(
            "{path} may hold secrets, so Lodestone does not write to it. Change it in your editor."
        )));
    }
    let root = Path::new(&project.root_path);
    Ok(Some(Git.keep_text(root, text).await?))
}

/// Writes a file when it still is what `stamp` says, looked at in the last moment.
fn write_over(project: &Project, path: &str, stamp: Option<&str>, text: &str) -> AppResult<()> {
    let file = file_of(project, path, true)?.ok_or_else(|| changed(path))?;
    let now = files::read(&file)?.map(|t| stamp_of(&t));
    if now.as_deref() != stamp {
        return Err(changed(path));
    }
    Ok(files::write(&file, text)?)
}

/// Takes one changed part of a file back to how it was committed. `stamp` is of the look that showed it.
#[tauri::command]
pub async fn code_take_out(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    part: CodePart,
    stamp: String,
) -> AppResult<Written> {
    let project = state.store.get_project(&project_id).await?;
    // Git may run a filter of the repository when it writes the file.
    require_trust(&project)?;
    let kept = match read(&project, &path)? {
        Some(before) => keep(&project, &path, &before).await?,
        None => None,
    };
    let part = Part {
        old_from: part.old_from,
        old_lines: part.old_lines,
        new_from: part.new_from,
        new_lines: part.new_lines,
    };
    let root = Path::new(&project.root_path);
    Git.take_part_out(root, &path, part, &stamp).await?;
    Ok(Written {
        stamp: read(&project, &path)?.map(|t| stamp_of(&t)),
        kept,
    })
}

/// Undoes [`code_save`] or [`code_take_out`]: the file is again what it was before, when nobody changed it since.
#[tauri::command]
pub async fn code_put_back(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    written: Written,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let root = Path::new(&project.root_path);
    let Some(kept) = written.kept else {
        // There was no file before, so it goes away again. Its text is what was committed.
        let file = file_of(&project, &path, false)?.ok_or_else(|| changed(&path))?;
        let now = files::read(&file)?.map(|t| stamp_of(&t));
        if now.is_none() || now != written.stamp {
            return Err(changed(&path));
        }
        return Ok(std::fs::remove_file(&file).map_err(files::at(&file))?);
    };
    let text = Git.kept_text(root, &kept).await?;
    let text = text
        .ok_or_else(|| AppError::new("not_found", "The text of before is not there any more."))?;
    write_over(&project, &path, written.stamp.as_deref(), &text)
}

/// Opens a file in the user's own editor, at a line when the editor is one that Lodestone knows.
#[tauri::command]
pub async fn code_open(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    line: Option<u32>,
) -> AppResult<()> {
    let project = state.store.get_project(&project_id).await?;
    let file = file_of(&project, &path, false)?.filter(|f| f.is_file());
    let file =
        file.ok_or_else(|| AppError::new("not_found", format!("{path} is not there any more.")))?;
    let commands = open_commands(&state).await?;
    let root = Path::new(&project.root_path);
    open_file(&commands, root, &file, line).map_err(|why| AppError::new("not_opened", why))
}

/// The newest commits of every branch, to draw how they go together.
#[tauri::command]
pub async fn git_history(
    state: State<'_, AppState>,
    project_id: String,
) -> AppResult<Vec<HistoryRow>> {
    let project = state.store.get_project(&project_id).await?;
    let all = Git
        .history(Path::new(&project.root_path), MOST_COMMITS)
        .await?;
    let row = |c: lodestone_git::HistoryCommit| HistoryRow {
        id: c.id,
        parents: c.parents,
        author: c.author,
        made_at: c.made_at,
        subject: c.subject,
        branches: c.branches,
    };
    Ok(all.into_iter().map(row).collect())
}

/// Its id in [`crate::active_runs::ActiveRuns`]: one question about the code of a project at a time.
fn asking_id(project_id: &str) -> String {
    format!("code-{project_id}")
}

fn reserve(state: &AppState, project_id: &str) -> AppResult<RunTicket> {
    let ticket = state
        .runs
        .reserve_for(&asking_id(project_id), Job::LookingAtCode);
    ticket.ok_or_else(|| AppError::new("busy", "Claude Code looks at this code already."))
}

/// Stops [`code_change`] or [`code_review`]. Does nothing when none runs.
#[tauri::command]
pub async fn code_stop(state: State<'_, AppState>, project_id: String) -> AppResult<()> {
    state.runs.cancel(&asking_id(&project_id));
    Ok(())
}

/// Lets Claude Code write other lines for the lines `from` to `to` of a file. Nothing is written: the user sees them first.
#[tauri::command]
pub async fn code_change(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    from: u32,
    to: u32,
    wish: String,
    stamp: String,
) -> AppResult<LinesAnswer> {
    if wish.trim().is_empty() {
        return Err(invalid("Write what should be different first."));
    }
    if is_secret(&path) {
        return Err(invalid(format!(
            "{path} may hold secrets, so Claude Code does not get it."
        )));
    }
    let project = state.store.get_project(&project_id).await?;
    let text = read(&project, &path)?.filter(|t| stamp_of(t) == stamp);
    let text = text.ok_or_else(|| changed(&path))?;
    let lines: Vec<&str> = text.lines().collect();
    let (first, last) = (from as usize, to as usize);
    if first == 0 || first > last || last > lines.len() {
        return Err(invalid("The file has no such lines."));
    }
    let chosen = lines[first - 1..last].join("\n");
    // What is hidden there would be written back hidden.
    if mask(&chosen) != chosen {
        return Err(invalid(
            "These lines look like they hold a secret, such as a key, so Claude Code does not get them. Change them by hand.",
        ));
    }
    let numbered = |(at, line): (usize, &&str)| format!("{}: {line}", at + 1);
    let start = first.saturating_sub(AROUND + 1);
    let end = (last + AROUND).min(lines.len());
    let around = lines.iter().enumerate().take(end).skip(start);
    let around: Vec<String> = around.map(numbered).collect();
    let around = mask(&around.join("\n"));
    let ticket = reserve(&state, &project_id)?;
    let planner = planner(&state).await?;
    let told = [wish.trim(), &path, &chosen, &around];
    Ok(planner.change_lines(&project, told, hear(&ticket)).await?)
}

/// Makes it possible to stop a run.
fn hear(ticket: &RunTicket) -> impl FnMut(PlanningEvent) + Send + '_ {
    |event| {
        if let PlanningEvent::Started { canceller, .. } = event {
            ticket.started(canceller);
        }
    }
}

/// Lets Claude Code look at what is not committed, and gives its notes at the lines. It is told nothing of files that may hold
/// secrets.
#[tauri::command]
pub async fn code_review(state: State<'_, AppState>, project_id: String) -> AppResult<NotesAnswer> {
    let project = state.store.get_project(&project_id).await?;
    require_trust(&project)?;
    let root = Path::new(&project.root_path);
    let look = Git.look_at_folder(root).await?;
    let shown = look
        .files
        .iter()
        .filter(|f| !f.is_repository && !is_secret(&f.path));
    let shown: Vec<_> = shown.collect();
    if shown.is_empty() {
        return Err(invalid("There is no change to look at."));
    }
    let counted = |f: &&lodestone_git::Change| {
        let text = match f.kind {
            ChangeKind::Deleted => None,
            _ => read(&project, &f.path).ok().flatten(),
        };
        let lines = text.map_or(0, |t| t.lines().count());
        (f.path.clone(), u32::try_from(lines).unwrap_or(u32::MAX))
    };
    let paths: Vec<(String, u32)> = shown.iter().map(counted).collect();
    let patch = without_secrets(&look.patch);
    let mut change: String = patch.chars().take(MAX_TOLD).collect();
    if change.len() < patch.len() {
        change += "\n(The rest is too long to show. Read the files.)\n";
        for (path, _) in &paths {
            change += &format!("{path}\n");
        }
    }
    let rules = state.work.rules_text(&project).await?;
    let mut links = String::new();
    for link in state
        .store
        .list_project_links(&project.workspace_id)
        .await?
    {
        if link.from_id == project.id || link.to_id == project.id {
            links += &format!("- {}\n{}\n", link.title, link.note.trim());
        }
    }
    let ticket = reserve(&state, &project_id)?;
    let planner = planner(&state).await?;
    let told = [rules.as_str(), &links, &change];
    let answer = planner.notes_on_change(&project, told, &paths, hear(&ticket));
    Ok(answer.await?)
}
