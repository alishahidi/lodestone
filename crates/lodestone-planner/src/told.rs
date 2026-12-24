//! What a session is told about the projects of a workspace, as text for its prompt.

use lodestone_domain::{Id, Project};

/// The sections of the prompts that are about a workspace.
const SECTIONS: [&str; 7] = [
    "part",
    "material",
    "item",
    "library",
    "projects",
    "links",
    "attachment",
];

/// A text that cannot open or close a section of the prompt: it can be a stranger's.
pub fn inside(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let after = &rest[at + 1..];
        safe.push_str(&rest[..=at]);
        rest = after;
        let name = after.trim_start_matches(['/', ' ', '\t']);
        let is_ours = |section: &str| {
            let start = name.get(..section.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(section))
        };
        if SECTIONS.into_iter().any(is_ours) {
            safe.push('\\');
        }
    }
    safe + rest
}

/// A name in one line, to stand between quotes.
pub fn in_line(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    inside(&words.join(" ").replace('"', "'"))
}

/// The projects with a name for each that no other one has.
pub fn names_of(projects: &[Project]) -> Vec<(Id, String)> {
    let is_twin = |p: &Project| {
        let same = |other: &&Project| other.name.eq_ignore_ascii_case(&p.name);
        projects.iter().filter(same).count() > 1
    };
    let name = |p: &Project| match is_twin(p) {
        true => format!("{} ({})", p.name, p.key_prefix),
        false => p.name.clone(),
    };
    projects.iter().map(|p| (p.id.clone(), name(p))).collect()
}
