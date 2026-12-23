//! The skills that come with Lodestone. They are part of the program: see `skills-builtin/`.

use lodestone_domain::SourceKind;
use lodestone_store::SourceDraft;

use super::claude::skill;
use super::tree::Beside;
use super::{Gathered, SourceLook};

/// Each skill: its name and its text.
const SKILLS: [(&str, &str); 5] = [
    (
        "a11y-review",
        include_str!("../../../../skills-builtin/a11y-review/SKILL.md"),
    ),
    (
        "api-contract-check",
        include_str!("../../../../skills-builtin/api-contract-check/SKILL.md"),
    ),
    (
        "database-migration",
        include_str!("../../../../skills-builtin/database-migration/SKILL.md"),
    ),
    (
        "find-the-cause",
        include_str!("../../../../skills-builtin/find-the-cause/SKILL.md"),
    ),
    (
        "release-notes",
        include_str!("../../../../skills-builtin/release-notes/SKILL.md"),
    ),
];

pub(super) fn look() -> SourceLook {
    let mut found = Gathered::default();
    for (name, text) in SKILLS {
        let place = format!("{name}/SKILL.md");
        skill(&mut found, name, &place, text, Beside::default());
    }
    SourceLook {
        source: SourceDraft {
            kind: SourceKind::BuiltIn,
            address: String::new(),
            name: "Skills of Lodestone".into(),
            revision: None,
        },
        items: found.items,
        notes: found.notes,
        is_pack: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find_secret;
    use lodestone_domain::library::slug;
    use std::collections::BTreeSet;

    #[test]
    fn every_skill_of_lodestone_is_built_in_and_can_be_taken() {
        let look = look();
        assert!(look.notes.is_empty());
        for item in &look.items {
            assert!(item.notes.is_empty(), "{item:?}");
            assert_eq!(slug(&item.name), item.name);
            assert_eq!(item.body.clone().checked().as_ref(), Ok(&item.body));
            assert_eq!(find_secret(&item.body), None);
        }
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills-builtin");
        let folders = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap());
        let folders = folders.filter(|e| e.path().is_dir());
        let folders: BTreeSet<String> = folders
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        let names: BTreeSet<String> = look.items.iter().map(|i| i.name.clone()).collect();
        assert_eq!(names, folders);
    }
}
