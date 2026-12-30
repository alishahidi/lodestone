//! Finds how the projects of a workspace depend on each other, from their manifests, API specs and source files.
//!
//! It only reads. No program is started, no link on the disk is followed, and nothing goes over
//! the network. What it finds is a suggestion: a person says whether it is true. What other
//! branches say comes from the caller, who asks git.

mod calls;
mod comments;
mod compare;
mod fits;
mod flat;
mod lines;
mod manifest;
mod named;
mod seen;
mod service;
mod source;
mod spec;
mod walk;

use std::path::{Path, PathBuf};

pub use fits::{compare as compare_sides, is_of_use, is_settings, FileText, Sides};
use lodestone_domain::links::LinkCall;
pub use lodestone_domain::FoundDraft;
use lodestone_domain::{Id, LinkKind};

/// A build file as another branch of a project has it.
#[derive(Debug, Clone)]
pub struct BranchFile {
    /// The branch, such as `origin/develop`.
    pub branch: String,
    /// The path from the folder of the project.
    pub path: String,
    /// What it says there.
    pub text: String,
}

/// Whether a file of a project says which packages it uses. Only such files of other branches are of use.
pub fn is_build_file(path: &str) -> bool {
    manifest::is_manifest(path) && walk::is_read(path)
}

/// A number that is another one when a file changed that says how a project is built or set up. As long as it stays the same,
/// looking for links again finds nothing new. It opens no file.
pub fn mark(root: &Path) -> u64 {
    walk::mark(root)
}

/// A project to look at.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its id.
    pub id: Id,
    /// Its name, for the reasons.
    pub name: String,
    /// Its folder.
    pub root: PathBuf,
    /// The build files of the branches that its people share, as far as they differ from what is in the folder.
    pub branches: Vec<BranchFile>,
}

/// What was found between some projects.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The links, by project, kind and title.
    pub links: Vec<FoundDraft>,
    /// What stands behind the links that were asked about. One whose projects could not be read is not here.
    pub calls: Vec<(Id, Vec<LinkCall>)>,
    /// The projects whose folder could not be read at all.
    pub unread: Vec<Id>,
    /// What was left out, in words for the user.
    pub notes: Vec<String>,
}

/// A link that the user has, to look at what stands behind it.
#[derive(Debug, Clone)]
pub struct Between {
    /// The link.
    pub link_id: Id,
    /// The project that gives something.
    pub from_id: Id,
    /// The project that uses it.
    pub to_id: Id,
    /// How.
    pub kind: LinkKind,
    /// What was seen at the last look. Only so can it be said that something is gone.
    pub known: Vec<LinkCall>,
}

/// Looks for links between projects. It can take seconds, and must not run where others wait for it.
pub fn find(places: &[Place]) -> Found {
    look(places, &[])
}

/// [`find`], and what stands behind the links that the user has.
pub fn look(places: &[Place], links: &[Between]) -> Found {
    let mut found = Found::default();
    let mut open = Vec::with_capacity(places.len());
    for place in places {
        match place.root.canonicalize() {
            Ok(root) if root.is_dir() => open.push(Place {
                root,
                ..place.clone()
            }),
            _ => {
                let name = &place.name;
                found
                    .notes
                    .push(format!("The folder of {name} could not be read."));
                found.unread.push(place.id.clone());
            }
        }
    }
    let roots: Vec<PathBuf> = open.iter().map(|p| p.root.clone()).collect();
    let mut all = Vec::with_capacity(open.len());
    for place in &open {
        let is_asked = |l: &Between| {
            l.kind == LinkKind::SharedConfig && [&l.from_id, &l.to_id].contains(&&place.id)
        };
        let (mut seen, notes) = seen::look(place, &roots, links.iter().any(is_asked));
        seen.is_whole = notes.is_empty();
        found.notes.extend(notes);
        all.push(seen);
    }
    found.links = compare::links(&all);
    let others: Vec<&seen::Seen> = all.iter().collect();
    let by_id = |id: &Id| all.iter().find(|p| p.id == *id);
    let calls = links.iter().filter_map(|link| {
        let (giver, user) = (by_id(&link.from_id)?, by_id(&link.to_id)?);
        let calls = calls::between(giver, user, link.kind, &link.known, &others);
        Some((link.link_id.clone(), calls))
    });
    found.calls = calls.collect();
    found
}
