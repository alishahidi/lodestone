//! What a proposal makes of the library as it is now.

use serde::{Deserialize, Serialize};

use super::{Addition, ItemEdit, ProposalDraft};
use crate::entities::Id;
use crate::library::{same_file, ItemBody, LibraryItem};

/// One item that a proposal adds or changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Placed {
    /// The item that changes. `None` for a new one.
    pub item_id: Option<Id>,
    /// Its name.
    pub name: String,
    /// The projects that use it. `None` means every one.
    pub used_by: Option<Vec<Id>>,
    /// What it says now. `None` for a new one.
    pub before: Option<ItemBody>,
    /// What it would say.
    pub after: ItemBody,
}

/// How much of the words that are not there any more is shown.
const SHOWN: usize = 60;

/// What becomes of the library when a proposal is accepted: first what it adds, then each item that it
/// changes. Or why the proposal does not fit the library, in words for the user.
pub fn place(draft: &ProposalDraft, items: &[LibraryItem]) -> Result<Vec<Placed>, String> {
    let mut placed: Vec<Placed> = Vec::new();
    if let Addition::Item { body, projects } = &draft.adds {
        let body = body.clone().checked()?;
        body.slug_for(&draft.title)?;
        let own = (body.kind(), draft.title.as_str());
        let twin = |i: &&LibraryItem| same_file((i.body.kind(), &i.name), own);
        if let Some(twin) = items.iter().find(twin) {
            return Err(format!(
                "There is \"{}\" ({}) already. It would be the same file.",
                twin.name,
                twin.body.kind().as_str().replace('_', " ")
            ));
        }
        placed.push(Placed {
            item_id: None,
            name: draft.title.clone(),
            used_by: projects.clone(),
            before: None,
            after: body,
        });
    }
    for edit in &draft.edits {
        let is_it = |p: &&mut Placed| p.item_id.as_ref() == Some(&edit.item_id);
        // A second change of one item goes on from the first.
        if let Some(there) = placed.iter_mut().find(is_it) {
            there.after = in_item(&there.name, &there.after, edit)?;
            continue;
        }
        let item = items.iter().find(|i| i.id == edit.item_id);
        let item = item.ok_or("An item that it changes is not in the library any more.")?;
        placed.push(Placed {
            item_id: Some(item.id.clone()),
            name: item.name.clone(),
            used_by: item.used_by.clone(),
            before: Some(item.body.clone()),
            after: in_item(&item.name, &item.body, edit)?,
        });
    }
    Ok(placed)
}

fn in_item(name: &str, body: &ItemBody, edit: &ItemEdit) -> Result<ItemBody, String> {
    let text = body.text().ok_or_else(|| {
        format!("\"{name}\" has no text that can be changed in parts. Change it in the Library.")
    })?;
    let new = edited(text, edit).map_err(|why| format!("\"{name}\" {why}"))?;
    let body = body.clone().with_text(&new).checked();
    body.map_err(|why| format!("\"{name}\" cannot be changed like this: {why}"))
}

/// A text with an edit in it. The error goes on after the name of what the text is from.
pub fn edited(text: &str, edit: &ItemEdit) -> Result<String, String> {
    if edit.old.trim().is_empty() {
        return Ok(format!("{}\n{}", text.trim_end(), edit.new.trim_end()));
    }
    let mut places = text.match_indices(&edit.old).map(|(at, _)| at);
    let Some(at) = places.next() else {
        return Err(format!(
            "does not say \"{}\" any more.",
            start_of(&edit.old)
        ));
    };
    if places.next().is_some() {
        return Err(format!("says \"{}\" more than once.", start_of(&edit.old)));
    }
    let (before, rest) = text.split_at(at);
    let mut after = &rest[edit.old.len()..];
    let is_whole_line = before.is_empty() || before.ends_with('\n');
    if edit.new.is_empty() && is_whole_line {
        // The line goes, not only its words.
        let next = after.strip_prefix("\r\n").or(after.strip_prefix('\n'));
        after = next.unwrap_or(after);
    }
    Ok(format!("{before}{}{after}", edit.new))
}

fn start_of(words: &str) -> String {
    let line = words.trim().lines().next().unwrap_or_default();
    match line.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::Confidence;

    fn rule(id: &str, name: &str, text: &str) -> LibraryItem {
        LibraryItem {
            id: id.into(),
            workspace_id: "w".into(),
            project_id: None,
            overrides_id: None,
            source_id: None,
            name: name.into(),
            enabled: true,
            used_by: None,
            body: body(text),
            version: 1,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn body(text: &str) -> ItemBody {
        ItemBody::Rule {
            paths: vec![],
            priority: 50,
            text: text.into(),
        }
    }

    fn edit(item: &str, old: &str, new: &str) -> ItemEdit {
        ItemEdit {
            item_id: item.into(),
            old: old.into(),
            new: new.into(),
        }
    }

    fn draft(title: &str, adds: Addition, edits: Vec<ItemEdit>) -> ProposalDraft {
        ProposalDraft {
            title: title.into(),
            adds,
            edits,
            excerpt: "x".into(),
            place: "Pasted text".into(),
            is_quoted: true,
            confidence: Confidence::High,
            question: String::new(),
            overlap: None,
        }
    }

    #[test]
    fn words_are_changed_where_they_stand() {
        let text = "One.\nTwo.\nThree.";
        let of = |old: &str, new: &str| edited(text, &edit("a", old, new));
        assert_eq!(of("Two", "Zwei").unwrap(), "One.\nZwei.\nThree.");
        // A line that goes leaves no gap.
        assert_eq!(of("Two.", "").unwrap(), "One.\nThree.");
        assert_eq!(of("One.\n", "").unwrap(), "Two.\nThree.");
        assert_eq!(of("Three.", "").unwrap(), "One.\nTwo.\n");
        assert_eq!(of(" wo", ""), Err("does not say \"wo\" any more.".into()));
        assert_eq!(of("wo.", "").unwrap(), "One.\nT\nThree.");
        assert_eq!(of("", "Four.\n").unwrap(), "One.\nTwo.\nThree.\nFour.");
        assert!(of("e.", "x").unwrap_err().contains("more than once"));
        let long = "ü".repeat(100);
        assert!(of(&long, "").unwrap_err().chars().count() < 100);
    }

    #[test]
    fn a_proposal_adds_one_item_and_changes_others() {
        let library = [rule("j", "Java style", "Use records.\nUse BigDecimal.")];
        let money = Addition::Item {
            body: body("Minor units."),
            projects: Some(vec!["p".into()]),
        };
        let edits = vec![
            edit("j", "Use BigDecimal.", ""),
            edit("j", "Use records.", "Use records for DTOs."),
        ];
        let placed = place(&draft("Money", money.clone(), edits), &library).unwrap();
        assert_eq!(placed.len(), 2);
        assert_eq!(
            (placed[0].name.as_str(), &placed[0].before),
            ("Money", &None)
        );
        assert_eq!(placed[0].after.text(), Some("Minor units."));
        assert_eq!(placed[1].before.as_ref(), Some(&library[0].body));
        assert_eq!(placed[1].after.text(), Some("Use records for DTOs.\n"));

        let why = |draft: ProposalDraft| place(&draft, &library).unwrap_err();
        let twin = draft("java-style", money, vec![]);
        assert!(why(twin).contains("\"Java style\" (rule) already"));
        let gone = draft("x", Addition::Nothing, vec![edit("gone", "a", "b")]);
        assert!(why(gone).contains("not in the library any more"));
        let changed = draft("x", Addition::Nothing, vec![edit("j", "Use classes.", "b")]);
        assert!(why(changed).contains("\"Java style\" does not say"));
        let all = "Use records.\nUse BigDecimal.";
        let empty = draft("x", Addition::Nothing, vec![edit("j", all, "")]);
        assert!(why(empty).contains("empty"));
    }

    #[test]
    fn an_item_without_a_text_is_not_changed_in_parts() {
        let mut hook = rule("h", "Tests", "");
        hook.body = ItemBody::Hook {
            event: "Stop".into(),
            matcher: String::new(),
            command: "make test".into(),
            timeout_secs: None,
            status_message: String::new(),
            known_failures: String::new(),
            files: vec![],
        };
        let change = draft("x", Addition::Nothing, vec![edit("h", "make", "just")]);
        assert!(place(&change, &[hook])
            .unwrap_err()
            .contains("in the Library"));
    }
}
