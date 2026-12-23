//! What a session is told about a workspace and about what was dropped, as text for its prompt.

use lodestone_context::secrets::mask;
use lodestone_domain::{Id, ItemBody, LibraryItem, Material, MaterialContent, Project};
use lodestone_runner::Attachment;

/// Most text of the library in one prompt, in bytes. What comes after it is only named.
const MAX_LIBRARY: usize = 200_000;

/// The names of the sections of our prompts.
const SECTIONS: [&str; 5] = ["part", "material", "item", "library", "projects"];

/// A text that cannot open or close a section of the prompt: it can be a stranger's.
fn inside(text: &str) -> String {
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
fn in_line(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    inside(&words.join(" ").replace('"', "'"))
}

/// The projects with a name for each that no other one has.
pub(crate) fn names_of(projects: &[Project]) -> Vec<(Id, String)> {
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

/// The projects, one line each.
pub(crate) fn projects_text(projects: &[Project], names: &[(Id, String)]) -> String {
    let line = |(project, (_, name)): (&Project, &(Id, String))| match project.stack_hint.trim() {
        "" => format!("- {name}"),
        hint => format!("- {name}: {}", in_line(hint)),
    };
    let lines: Vec<_> = projects.iter().zip(names).map(line).collect();
    match lines.is_empty() {
        true => "There is no project yet.".into(),
        false => lines.join("\n"),
    }
}

/// The items of the library, numbered from `L1`.
pub(crate) fn library_text(items: &[LibraryItem], names: &[(Id, String)]) -> String {
    let mut left = MAX_LIBRARY;
    let mut lines = Vec::new();
    for (n, item) in (1..).zip(items) {
        let kind = item.body.kind().as_str();
        let mut head = format!(
            "L{n}, {kind} \"{}\", for {}",
            in_line(&item.name),
            users(item, names)
        );
        if !item.enabled {
            head.push_str(", switched off");
        }
        let text = inside(&mask(&content(&item.body)));
        let Some(rest) = left.checked_sub(text.len()) else {
            lines.push(format!("{head}. Its text is too long to be shown here."));
            continue;
        };
        left = rest;
        lines.push(format!("<item>\n{head}\n{text}\n</item>"));
    }
    match lines.is_empty() {
        true => "The library is empty.".into(),
        false => lines.join("\n"),
    }
}

/// Who uses an item.
fn users(item: &LibraryItem, names: &[(Id, String)]) -> String {
    let used_by = match (&item.project_id, &item.used_by) {
        (Some(only), _) => std::slice::from_ref(only),
        (None, Some(some)) => some.as_slice(),
        (None, None) => return "every project".into(),
    };
    let users = names.iter().filter(|(id, _)| used_by.contains(id));
    let users: Vec<_> = users.map(|(_, name)| name.as_str()).collect();
    match users.is_empty() {
        true => "no project".into(),
        false => users.join(", "),
    }
}

/// What an item says. How a server is started is nobody's business here.
fn content(body: &ItemBody) -> String {
    let text = body.text().unwrap_or_default();
    match body {
        ItemBody::Rule { paths, .. } if !paths.is_empty() => {
            format!("Paths: {}\n\n{text}", paths.join(", "))
        }
        ItemBody::Skill {
            description, files, ..
        } if !files.is_empty() => {
            let files: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
            let files = files.join(", ");
            format!("Description: {description}\nFiles: {files}\n\n{text}")
        }
        ItemBody::Agent { description, .. }
        | ItemBody::Skill { description, .. }
        | ItemBody::Command { description, .. } => format!("Description: {description}\n\n{text}"),
        ItemBody::Context { path, .. } => format!("File: {path}\n\n{text}"),
        ItemBody::Hook {
            event,
            matcher,
            command,
            ..
        } => format!("Event: {event}\nMatcher: {matcher}\nCommand: {command}"),
        _ => text.to_owned(),
    }
}

/// The items whose texts fit into one prompt, and the names of the others.
pub(crate) fn that_fit(items: Vec<LibraryItem>) -> (Vec<LibraryItem>, Vec<String>) {
    let mut left = MAX_LIBRARY;
    let (mut fit, mut others) = (Vec::new(), Vec::new());
    for item in items {
        match left.checked_sub(inside(&mask(&content(&item.body))).len()) {
            Some(rest) => {
                left = rest;
                fit.push(item);
            }
            None => others.push(item.name),
        }
    }
    (fit, others)
}

/// The items of the library as something to quote from, each under its name and as the prompt shows it.
pub(crate) fn as_material(items: &[LibraryItem]) -> Vec<Material> {
    let part = |item: &LibraryItem| Material {
        name: item.name.clone(),
        content: MaterialContent::Text(mask(&content(&item.body))),
    };
    items.iter().map(part).collect()
}

/// The texts that were dropped, and the names of what comes with the prompt.
pub(crate) fn material_text(material: &[Material]) -> String {
    let part = |m: &Material| match &m.content {
        MaterialContent::Text(text) => {
            let name = in_line(&m.name);
            format!("<part name=\"{name}\">\n{}\n</part>", inside(text))
        }
        MaterialContent::File { .. } => {
            format!("<part name=\"{}\">see below</part>", in_line(&m.name))
        }
    };
    material.iter().map(part).collect::<Vec<_>>().join("\n")
}

/// The pictures and PDFs that were dropped.
pub(crate) fn attachments(material: &[Material]) -> Vec<Attachment> {
    let files = material.iter().filter_map(|m| match &m.content {
        MaterialContent::Text(_) => None,
        MaterialContent::File { media_type, bytes } => Some(Attachment {
            name: m.name.clone(),
            media_type: media_type.clone(),
            bytes: bytes.clone(),
        }),
    });
    files.collect()
}
