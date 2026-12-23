//! Takes what somebody changed by hand in a project's file over into the library.

use lodestone_domain::LibraryItem;
use lodestone_store::ItemDraft;

use crate::apply::{LibraryError, ProjectLibrary, Result};
use crate::files::{file_of, Content};
use crate::form::plain;
use crate::look::{FileLook, READ_AGENTS};
use crate::part::Parted;
use crate::secret::find_secret;

/// Where a change goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullTo {
    /// Into the item, for every project that uses it.
    Library,
    /// Into a version of the item for this project only.
    ThisProject,
}

impl ProjectLibrary<'_> {
    /// Takes the text of a file into the item it was made from, and gives the item as it is now. `stamp` is
    /// that of the look which the user has seen.
    pub async fn pull(&self, path: &str, to: PullTo, stamp: &str) -> Result<LibraryItem> {
        let (state, look) = {
            let _guard = crate::apply::ONE_AT_A_TIME.lock().await;
            self.look_now().await?
        };
        if look.stamp != stamp {
            return Err(LibraryError::Changed);
        }
        let file = look.files.iter().find(|f| f.path == path);
        let change = file
            .ok_or_else(|| "This file is not from the library.".to_owned())
            .and_then(|file| changed_item(file, &state.items))
            .map_err(LibraryError::NotPulled)?;
        let item = state.items.into_iter().find(|i| i.id == change.item);
        let Some(item) = item else {
            return Err(LibraryError::Changed);
        };
        let item = self.save_pulled(item, &change, to).await?;
        // The file says the same as the library now, so it is Lodestone's again.
        self.look().await?;
        Ok(item)
    }

    async fn save_pulled(
        &self,
        item: LibraryItem,
        change: &Change,
        to: PullTo,
    ) -> Result<LibraryItem> {
        let body = match &change.file {
            Some(file) => item.body.clone().with_file(file, &change.text),
            None => item.body.clone().with_text(&change.text),
        };
        if find_secret(&body).is_some() {
            let why =
                "The text holds a secret, such as a key. Secrets do not belong into the library.";
            return Err(LibraryError::NotPulled(why.into()));
        }
        if to == PullTo::ThisProject && item.project_id.is_none() {
            let project = &self.project.id;
            return Ok(self
                .store
                .override_library_item(&item.id, project, body)
                .await?);
        }
        let draft = ItemDraft {
            name: item.name,
            used_by: item.used_by,
            body,
        };
        Ok(self
            .store
            .update_library_item(&item.id, item.version, draft)
            .await?)
    }
}

impl FileLook {
    /// Why a change of this file cannot be taken into the library. `None` when it can.
    pub fn why_not_pulled(&self, items: &[LibraryItem]) -> Option<String> {
        changed_item(self, items).err()
    }
}

/// What somebody changed by hand.
struct Change {
    /// The id of the item.
    item: String,
    /// The file of the item. `None` for its own text.
    file: Option<String>,
    /// The new text.
    text: String,
}

impl From<(String, String)> for Change {
    fn from((item, text): (String, String)) -> Self {
        Self {
            item,
            file: None,
            text,
        }
    }
}

/// The item that a file was changed in by hand, and its new text.
fn changed_item(file: &FileLook, items: &[LibraryItem]) -> std::result::Result<Change, String> {
    let Some(disk) = file.before.as_deref().map(plain) else {
        return Err(
            "The file is gone. Switch the item off if this project does not need it.".into(),
        );
    };
    match (&file.wanted, &file.items[..]) {
        (None, _) => Err("The library does not have this any more.".into()),
        (Some(_), []) => Err("Lodestone writes this file from the whole library.".into()),
        (Some(Content::Values(_)), _) => {
            Err("Values in a JSON file cannot be taken over. Change them in the library.".into())
        }
        (Some(Content::Whole(wanted)), [id, others @ ..]) => {
            let item = items.iter().find(|i| i.id == *id);
            if let Some(own) = item.and_then(|i| file_of(i, &file.path)) {
                if !others.is_empty() {
                    return Err(
                        "More than one hook has this file. Change it in the library.".into(),
                    );
                }
                return Ok(Change {
                    item: id.clone(),
                    file: Some(own.path.clone()),
                    text: file.before.clone().unwrap_or_default(),
                });
            }
            if item.is_none_or(|i| i.body.text().is_none()) {
                return Err("This list belongs to a hook. Change it in the library.".into());
            }
            let text = text_below_fields(wanted, &disk)?;
            Ok((id.clone(), said(text)?).into())
        }
        (Some(Content::Part(_)), ids) => {
            let parted = Parted::new(&disk)?;
            let Some(part) = parted.part else {
                return Err("Lodestone's part of the file is gone.".into());
            };
            let texts: Vec<(&str, String)> = ids
                .iter()
                .filter_map(|id| items.iter().find(|i| i.id == *id))
                .filter_map(|i| Some((i.id.as_str(), plain(i.body.text()?))))
                .collect();
            Ok(changed_text(part, &texts)?.into())
        }
    }
}

fn said(text: &str) -> std::result::Result<String, String> {
    if text.trim().is_empty() {
        return Err(
            "Nothing is left of the text. Switch the item off if this project does not need it."
                .into(),
        );
    }
    Ok(text.trim_matches('\n').to_owned())
}

/// What stands below the fields at the top of a file, when these are still as Lodestone wrote them.
fn text_below_fields<'a>(wanted: &str, disk: &'a str) -> std::result::Result<&'a str, String> {
    let changed = "The fields at the top of the file were changed. Change them in the library.";
    let Some(fields) = wanted.strip_prefix("---\n") else {
        // Fields that were not there before.
        return match disk.starts_with("---\n") {
            true => Err(changed.into()),
            false => Ok(disk),
        };
    };
    let end = fields.find("\n---\n").map_or(0, |at| at + "\n---\n".len());
    let fields = &wanted[.."---\n".len() + end];
    disk.strip_prefix(fields).ok_or_else(|| changed.into())
}

/// Finds the one text that differs in a part made of several, by what stands before and after it.
fn changed_text(
    part: &str,
    texts: &[(&str, String)],
) -> std::result::Result<(String, String), String> {
    let mut rest = part
        .strip_prefix(READ_AGENTS)
        .unwrap_or(part)
        .trim_matches('\n');
    let mut left = texts;
    let mut above = None;
    while let [first, others @ ..] = left {
        let Some(below) = below(rest, first.1.trim()) else {
            break;
        };
        rest = below;
        above = Some(first);
        left = others;
    }
    let mut under = None;
    while let [others @ .., last] = left {
        let Some(start) = rest.strip_suffix(last.1.trim()) else {
            break;
        };
        if !(start.is_empty() || start.ends_with('\n')) {
            break;
        }
        rest = start.trim_end_matches('\n');
        under = Some(last);
        left = others;
    }
    match (left, above, under) {
        ([(id, _)], ..) => Ok(((*id).to_owned(), said(rest)?)),
        // Something new between two texts goes to the one above it.
        ([], Some((id, text)), _) => Ok(((*id).to_owned(), said(&format!("{text}{rest}"))?)),
        ([], None, Some((id, text))) => Ok(((*id).to_owned(), said(&format!("{rest}\n\n{text}"))?)),
        _ => Err("More than one text in this file was changed. Change them in the library.".into()),
    }
}

/// What stands below these lines, when a text begins with them.
fn below<'a>(text: &'a str, lines: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(lines)?;
    match rest.is_empty() || rest.starts_with('\n') {
        // The empty line between two texts is Lodestone's, but one line further is somebody's.
        true => Some(rest.trim_start_matches('\n')),
        false => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changed_text_is_found_among_several() {
        let texts = [
            ("a", plain("One.\nTwo.")),
            ("b", plain("Three.")),
            ("c", plain("Four.")),
        ];
        let found = |part: &str| changed_text(part, &texts);
        let is = |id: &str, text: &str| Ok((id.to_owned(), text.to_owned()));
        assert_eq!(
            found("One.\nTwo.\n\nThree, or more.\n\nFour.\n"),
            is("b", "Three, or more.")
        );
        assert_eq!(
            found("@AGENTS.md\n\nOne.\nMore.\nTwo.\n\nThree.\n\nFour.\n"),
            is("a", "One.\nMore.\nTwo.")
        );
        assert_eq!(
            found("One.\nTwo.\n\nThree.\nNew.\n\nFour.\n"),
            is("b", "Three.\nNew.")
        );
        assert_eq!(
            found("New.\n\nOne.\nTwo.\n\nThree.\n\nFour.\n"),
            is("a", "New.\n\nOne.\nTwo.")
        );
        // Two changes, and one that is gone.
        assert!(found("One.\n\nThree!\n\nFour.\n").is_err());
        assert!(found("One.\nTwo.\n\nFour.\n").is_err());
        // The beginning of a line is not the line.
        assert_eq!(changed_text("Three.5\n", &texts[1..2]), is("b", "Three.5"));
        assert_eq!(
            changed_text("Four.\nNew.\n", &texts[2..]),
            is("c", "Four.\nNew.")
        );
    }

    #[test]
    fn fields_that_changed_are_not_taken_over() {
        let wanted = "---\npaths:\n  - \"src/**\"\n---\n\nBe kind.\n";
        let changed = wanted.replace("kind", "quick");
        assert_eq!(text_below_fields(wanted, &changed), Ok("\nBe quick.\n"));
        let paths = wanted.replace("src", "app");
        assert!(text_below_fields(wanted, &paths).is_err());
        assert!(text_below_fields("Be kind.\n", wanted).is_err());
        assert_eq!(
            text_below_fields("Be kind.\n", "Be quick.\n"),
            Ok("Be quick.\n")
        );
    }
}
