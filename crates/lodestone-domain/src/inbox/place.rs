//! What a proposal makes of the library as it is now.

use serde::{Deserialize, Serialize};

use super::{Addition, ItemEdit, ProposalDraft, Removal};
use crate::entities::Id;
use crate::library::{same_file, InstructionFile, ItemBody, LibraryItem};

/// One item that a proposal adds, changes or removes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Placed {
    /// The item that changes or goes. `None` for a new one.
    pub item_id: Option<Id>,
    /// Its name.
    pub name: String,
    /// The projects that use it. `None` means every one.
    pub used_by: Option<Vec<Id>>,
    /// What it says now. `None` for a new one.
    pub before: Option<ItemBody>,
    /// What it would say. `None` for one that goes.
    pub after: Option<ItemBody>,
}

impl Placed {
    /// Whether it adds, changes or removes something that starts a program.
    pub fn is_about_program(&self) -> bool {
        let both = [&self.before, &self.after];
        both.into_iter().flatten().any(ItemBody::starts_program)
    }
}

/// Why a change has no place.
const GONE: &str = "An item that it changes is not in the library any more.";

/// How much of the words that are not there any more is shown.
const SHOWN: usize = 60;

/// What becomes of the library when a proposal is accepted: first what it adds, then each item that it
/// changes, then what it removes. Or why the proposal does not fit the library, in words for the user.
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
        if let ItemBody::Context { path, .. } = &body {
            let is_there = |i: &&LibraryItem| match &i.body {
                ItemBody::Context { path: other, .. } => {
                    other.to_lowercase() == path.to_lowercase() && overlaps(&users(i), projects)
                }
                _ => false,
            };
            if let Some(there) = items.iter().find(is_there) {
                let name = &there.name;
                return Err(format!("\"{name}\" is the file {path} already."));
            }
        }
        placed.push(Placed {
            item_id: None,
            name: draft.title.clone(),
            used_by: projects.clone(),
            before: None,
            after: Some(body),
        });
    }
    for edit in &draft.edits {
        let is_it = |p: &&mut Placed| p.item_id.as_ref() == Some(&edit.item_id);
        // A second change of one item goes on from the first.
        if let Some(there) = placed.iter_mut().find(is_it) {
            let now = there.after.take().ok_or(GONE)?;
            there.after = Some(in_item(&there.name, &now, edit)?);
            continue;
        }
        let item = items.iter().find(|i| i.id == edit.item_id);
        let item = item.ok_or(GONE)?;
        placed.push(Placed {
            item_id: Some(item.id.clone()),
            name: item.name.clone(),
            used_by: users(item),
            before: Some(item.body.clone()),
            after: Some(in_item(&item.name, &item.body, edit)?),
        });
    }
    for gone in &draft.removes {
        let item = items.iter().find(|i| i.id == gone.item_id);
        let item = item.ok_or("An item that it removes is not in the library any more.")?;
        if item.version != gone.version {
            return Err(format!(
                "\"{}\" was changed since Claude Code read it, and removing it could lose that.",
                item.name
            ));
        }
        can_go(item, gone, draft, items)?;
        placed.push(Placed {
            item_id: Some(item.id.clone()),
            name: item.name.clone(),
            used_by: users(item),
            before: Some(item.body.clone()),
            after: None,
        });
    }
    Ok(placed)
}

/// Whether an item can go without a project losing what it says: the one that the proposal names must still stand
/// in its place, and still say what it said.
fn can_go(
    item: &LibraryItem,
    gone: &Removal,
    draft: &ProposalDraft,
    items: &[LibraryItem],
) -> Result<(), String> {
    let name = &item.name;
    if draft.edits.iter().any(|e| e.item_id == item.id) {
        return Err(format!("It changes \"{name}\" and removes it too."));
    }
    if draft.removes.iter().any(|g| g.item_id == gone.stays_id) {
        return Err(no_cover(item));
    }
    let stays = covering(item, &[&gone.stays_id], items)?;
    let now = stays.body.text().unwrap_or_default();
    match lines(&gone.stays_text).all(|line| now.contains(line)) {
        true => Ok(()),
        false => Err(format!(
            "\"{}\" does not say any more what it said when Claude Code read it, so \"{name}\" cannot go.",
            stays.name
        )),
    }
}

/// The first of the named items that can stand in the place of `item`, or why it must stay.
pub(super) fn covering<'a>(
    item: &LibraryItem,
    named: &[&Id],
    items: &'a [LibraryItem],
) -> Result<&'a LibraryItem, String> {
    let name = &item.name;
    if item.project_id.is_some() {
        return Err(format!(
            "\"{name}\" belongs to one project. Delete it there."
        ));
    }
    let is_text = match &item.body {
        ItemBody::Rule { .. } => true,
        ItemBody::Skill { files, .. } => files.is_empty(),
        _ => false,
    };
    if !is_text {
        // Nobody can tell from the words whether another one does the same.
        return Err(format!(
            "Only a rule, or a skill without files, can be merged into another item. Delete \"{name}\" in the Library."
        ));
    }
    let has_version = |of: &Id| items.iter().any(|i| i.overrides_id.as_ref() == Some(of));
    if has_version(&item.id) {
        return Err(format!("A project has its own version of \"{name}\"."));
    }
    let mut named = named
        .iter()
        .filter_map(|id| items.iter().find(|i| i.id == **id));
    named
        .find(|other| other.id != item.id && stands_for(other, item, items))
        .ok_or_else(|| no_cover(item))
}

fn no_cover(item: &LibraryItem) -> String {
    format!(
        "No item that stays reaches the same projects and files as \"{}\", so something would be lost.",
        item.name
    )
}

/// Whether `other` reaches every session that `item` reaches.
fn stands_for(other: &LibraryItem, item: &LibraryItem, items: &[LibraryItem]) -> bool {
    let is_on = other.project_id.is_none() && (other.enabled || !item.enabled);
    let has_projects = match (&other.used_by, &item.used_by) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(others), Some(own)) => own.iter().all(|id| others.contains(id)),
    };
    // A project with its own version of `other` does not get what the library says there.
    let is_replaced = items
        .iter()
        .filter(|i| i.overrides_id.as_ref() == Some(&other.id))
        .any(|version| share_a_project(version, item));
    let has_files = match (&other.body, &item.body) {
        (ItemBody::Rule { paths: others, .. }, ItemBody::Rule { paths, .. }) => {
            let is_there = |path: &String| others.contains(path);
            others.is_empty() || (!paths.is_empty() && paths.iter().all(is_there))
        }
        // Every session of a project reads this file. `AGENTS.md` is not read by all.
        (ItemBody::Instructions { file, .. }, ItemBody::Rule { .. }) => {
            *file == InstructionFile::Claude
        }
        // A task gets a skill by its tags.
        (ItemBody::Skill { tags: others, .. }, ItemBody::Skill { tags, .. }) => {
            others.is_empty() || (!tags.is_empty() && tags.iter().all(|t| others.contains(t)))
        }
        _ => false,
    };
    is_on && has_projects && !is_replaced && has_files
}

/// The projects that have an item. `None` means every one.
fn users(item: &LibraryItem) -> Option<Vec<Id>> {
    match &item.project_id {
        Some(only) => Some(vec![only.clone()]),
        None => item.used_by.clone(),
    }
}

fn share_a_project(one: &LibraryItem, other: &LibraryItem) -> bool {
    overlaps(&users(one), &users(other))
}

fn overlaps(one: &Option<Vec<Id>>, other: &Option<Vec<Id>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one.iter().any(|id| other.contains(id)),
        _ => true,
    }
}

/// The lines of a text that say something.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty())
}

/// What the items that stay must go on saying, because this proposal removes others for it.
pub(super) fn relies_on(draft: &ProposalDraft) -> Vec<(Id, String)> {
    let said = |gone: &Removal| {
        let own = draft.edits.iter().filter(|e| e.item_id == gone.stays_id);
        let text = own.fold(gone.stays_text.clone(), |text, edit| {
            edited(&text, edit).unwrap_or(text)
        });
        (gone.stays_id.clone(), text)
    };
    draft.removes.iter().map(said).collect()
}

/// Whether a proposal takes away what an earlier one relied on.
pub(super) fn keeps(changes: &[Placed], relied: &[(Id, String)]) -> Result<(), String> {
    let text = |body: &Option<ItemBody>| {
        let text = body.as_ref().and_then(ItemBody::text);
        text.unwrap_or_default().to_owned()
    };
    for change in changes {
        let (before, after) = (text(&change.before), text(&change.after));
        let mut said = relied
            .iter()
            .filter(|(id, _)| change.item_id.as_ref() == Some(id))
            .flat_map(|(_, text)| lines(text));
        if said.any(|line| before.contains(line) && !after.contains(line)) {
            return Err(format!(
                "Another proposal removes an item because \"{}\" says this too. Only one of the two can be accepted.",
                change.name
            ));
        }
    }
    Ok(())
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
    if text.contains("\r\n") && !edit.old.contains('\r') {
        // Windows ends its lines with two signs, and whoever quotes a text writes one.
        let whole = |words: &str| words.replace("\r\n", "\n").replace('\n', "\r\n");
        let edit = ItemEdit {
            old: whole(&edit.old),
            new: whole(&edit.new),
            ..edit.clone()
        };
        return replaced(text, &edit);
    }
    replaced(text, edit)
}

fn replaced(text: &str, edit: &ItemEdit) -> Result<String, String> {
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
    use crate::inbox::{Confidence, Overlap};
    use crate::library::ItemFile;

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
            removes: vec![],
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
        assert_eq!(
            placed[0].after.as_ref().unwrap().text(),
            Some("Minor units.")
        );
        assert_eq!(placed[1].before.as_ref(), Some(&library[0].body));
        assert_eq!(
            placed[1].after.as_ref().unwrap().text(),
            Some("Use records for DTOs.\n")
        );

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

    /// Removes `goes`, and says that `stays` covers it.
    fn merge(goes: &str, stays: &str) -> ProposalDraft {
        let mut merge = draft("Once", Addition::Nothing, vec![]);
        merge.removes = vec![Removal {
            item_id: goes.into(),
            version: 1,
            stays_id: stays.into(),
            stays_text: "One.".into(),
        }];
        merge.overlap = Some(Overlap {
            item_id: stays.into(),
            why: String::new(),
            merge: String::new(),
        });
        merge
    }

    #[test]
    fn an_item_goes_when_another_one_covers_it() {
        let library = [
            rule("a", "Java style", "One."),
            rule("b", "Records", "Two."),
        ];
        let mut both = merge("b", "a");
        both.edits = vec![edit("a", "One.", "One. Two.")];
        let placed = place(&both, &library).unwrap();
        assert_eq!(placed.len(), 2);
        assert_eq!(
            (placed[1].name.as_str(), &placed[1].after),
            ("Records", &None)
        );
        let why = |draft: &ProposalDraft, items: &[LibraryItem]| place(draft, items).unwrap_err();
        both.edits.push(edit("b", "Two.", "Three."));
        assert!(why(&both, &library).contains("removes it too"));
        assert!(why(&merge("b", "b"), &library).contains("something would be lost"));
        assert!(why(&merge("b", "a"), &library[..1]).contains("not in the library any more"));

        // What changed on the way to the click is not lost.
        let mut newer = library.clone();
        newer[1].version = 2;
        assert!(why(&merge("b", "a"), &newer).contains("was changed since"));
        let mut own = library.clone();
        own[1].project_id = Some("p".into());
        assert!(why(&merge("b", "a"), &own).contains("belongs to one project"));
        own[1].project_id = None;
        own[0].overrides_id = Some("b".into());
        assert!(why(&merge("b", "a"), &own).contains("its own version"));

        // The one that stays can say more by now, but not less.
        let mut other = library.clone();
        other[0].body = body("Zero.\nOne. And more.");
        assert!(place(&merge("b", "a"), &other).is_ok());
        other[0].body = body("Zero.");
        assert!(why(&merge("b", "a"), &other).contains("does not say any more"));

        // A project has its own version of the one that stays, so it would not get the words.
        let mut version = rule("v", "Java style", "Three.");
        (version.project_id, version.overrides_id) = (Some("p".into()), Some("a".into()));
        let mut own = [library.to_vec(), vec![version]].concat();
        assert!(why(&merge("b", "a"), &own).contains("something would be lost"));
        own[1].used_by = Some(vec!["q".into()]);
        assert!(place(&merge("b", "a"), &own).is_ok());
    }

    #[test]
    fn only_words_can_be_covered_by_other_words() {
        let hook = |event: &str| ItemBody::Hook {
            event: event.into(),
            matcher: String::new(),
            command: "make test".into(),
            timeout_secs: None,
            status_message: String::new(),
            known_failures: String::new(),
            files: vec![],
        };
        let ItemBody::Skill {
            description,
            tags,
            text,
            ..
        } = with_tags(&[])
        else {
            panic!("it is a skill");
        };
        let script = ItemFile {
            path: "release.sh".into(),
            text: "make".into(),
            executable: true,
        };
        let with_file = ItemBody::Skill {
            description,
            tags,
            text,
            files: vec![script],
        };
        let document = |path: &str| ItemBody::Context {
            path: path.into(),
            text: "x".into(),
        };
        for (goes, stays) in [
            (hook("PreToolUse"), hook("Stop")),
            (with_file, with_tags(&[])),
            (document("a.md"), document("b.md")),
        ] {
            let (mut a, mut b) = (rule("a", "A", ""), rule("b", "B", ""));
            (a.body, b.body) = (stays, goes);
            let why = place(&merge("b", "a"), &[a, b]).unwrap_err();
            assert!(why.contains("Only a rule"), "{why}");
        }
    }

    #[test]
    fn a_new_document_is_not_the_file_of_an_old_one() {
        let document = |path: &str| ItemBody::Context {
            path: path.into(),
            text: "x".into(),
        };
        let mut old = rule("a", "Glossary", "");
        (old.body, old.used_by) = (document("docs/glossary.md"), Some(vec!["p".into()]));
        let new = |projects: Option<Vec<Id>>| {
            let body = document("docs/Glossary.md");
            draft("Words", Addition::Item { body, projects }, vec![])
        };
        for projects in [None, Some(vec!["p".into()])] {
            let why = place(&new(projects), std::slice::from_ref(&old)).unwrap_err();
            assert!(why.contains("already"), "{why}");
        }
        assert!(place(&new(Some(vec!["q".into()])), &[old]).is_ok());
    }

    #[test]
    fn lines_of_windows_are_changed_too() {
        let of = |old: &str, new: &str| edited("One.\r\nTwo.\r\nThree.", &edit("a", old, new));
        assert_eq!(of("One.\nTwo.", "a\nb").unwrap(), "a\r\nb\r\nThree.");
        assert_eq!(of("Two.", "").unwrap(), "One.\r\nThree.");
    }

    #[test]
    fn the_item_that_stays_reaches_as_much() {
        let fits = |change: fn(&mut LibraryItem, &mut LibraryItem)| {
            let (mut stays, mut goes) = (rule("a", "A", "One."), rule("b", "B", "Two."));
            change(&mut stays, &mut goes);
            let mut merge = merge("b", "a");
            merge.removes[0].stays_text = String::new();
            place(&merge, &[stays, goes]).is_ok()
        };
        assert!(fits(|_, _| ()));
        assert!(fits(|_, goes| goes.used_by = Some(vec!["p".into()])));
        assert!(!fits(|stays, _| stays.used_by = Some(vec!["p".into()])));
        assert!(fits(|stays, goes| {
            stays.used_by = Some(vec!["p".into(), "q".into()]);
            goes.used_by = Some(vec!["q".into()]);
        }));
        assert!(!fits(|stays, goes| {
            stays.used_by = Some(vec!["p".into()]);
            goes.used_by = Some(vec!["p".into(), "q".into()]);
        }));
        assert!(!fits(|stays, _| stays.enabled = false));
        assert!(!fits(|stays, _| stays.project_id = Some("p".into())));
        assert!(fits(|stays, goes| {
            (stays.enabled, goes.enabled) = (false, false);
        }));
        assert!(fits(|_, goes| goes.body = with_paths(&["*.java"])));
        assert!(!fits(|stays, _| stays.body = with_paths(&["*.java"])));
        assert!(fits(|stays, goes| {
            stays.body = with_paths(&["*.java", "*.kt"]);
            goes.body = with_paths(&["*.kt"]);
        }));
        assert!(!fits(
            |stays, _| stays.body = ItemBody::Template { text: "x".into() }
        ));
        let instructions = |file| ItemBody::Instructions {
            file,
            text: "x".into(),
        };
        for (file, is_read) in [
            (InstructionFile::Claude, true),
            (InstructionFile::Agents, false),
        ] {
            let (mut stays, goes) = (rule("a", "A", ""), rule("b", "B", "Two."));
            stays.body = instructions(file);
            let mut merge = merge("b", "a");
            merge.removes[0].stays_text = "x".into();
            assert_eq!(place(&merge, &[stays, goes]).is_ok(), is_read);
        }
        assert!(!fits(|stays, goes| {
            (stays.body, goes.body) = (with_tags(&["db"]), with_tags(&[]));
        }));
        assert!(fits(|stays, goes| {
            (stays.body, goes.body) = (with_tags(&[]), with_tags(&["db"]));
        }));
    }

    fn with_paths(files: &[&str]) -> ItemBody {
        ItemBody::Rule {
            paths: files.iter().map(|&f| f.into()).collect(),
            priority: 50,
            text: "x".into(),
        }
    }

    fn with_tags(tags: &[&str]) -> ItemBody {
        ItemBody::Skill {
            description: "x".into(),
            tags: tags.iter().map(|&t| t.into()).collect(),
            text: "x".into(),
            files: vec![],
        }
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
