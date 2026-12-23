//! Names for items that were only files before.

use std::collections::HashSet;

use lodestone_domain::library::slug;
use lodestone_domain::{ItemBody, LibraryKind};

use super::Found;

/// A readable name for a file, when it becomes the same file again: `java-style` is "Java style".
pub(super) fn title(stem: &str) -> String {
    let words = stem.replace('-', " ");
    let mut letters = words.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let title = format!("{}{}", first.unwrap_or_default(), letters.as_str());
    if slug(&title) == stem {
        title
    } else {
        stem.to_owned()
    }
}

/// Says when an agent, a skill or a command gets another name than it had: people type these.
pub(super) fn note_new_name(name: &str) -> Option<String> {
    let slug = slug(name);
    (slug != name).then(|| format!("Its name was {name}, and becomes {slug}."))
}

/// Gives hooks and documents of one name a number each. Nobody named these, so two can be the same.
/// Other kinds of one name would be one file, and that is told when they are compared with the library.
pub(super) fn tell_apart(items: &mut [Found]) {
    let mut used: HashSet<(LibraryKind, String)> = HashSet::new();
    for item in items {
        let kind = item.body.kind();
        let was = item.name.clone();
        let is_named_here = matches!(item.body, ItemBody::Hook { .. } | ItemBody::Context { .. });
        let mut number = 1;
        while !used.insert((kind, slug(&item.name))) && is_named_here {
            number += 1;
            item.name = format!("{was} {number}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_the_same_file_again() {
        for (stem, name) in [
            ("java-style", "Java style"),
            ("tests", "Tests"),
            ("über-uns", "Über uns"),
            ("java_style", "Java_style"),
            // These would become another file.
            ("a--b", "a--b"),
            ("README", "README"),
        ] {
            assert_eq!(title(stem), name);
        }
        assert_eq!(note_new_name("fix-it"), None);
        assert!(note_new_name("Fix.It").unwrap().contains("becomes fix-it"));
    }
}
