//! Finds how the projects of a workspace depend on each other, from their manifests, API specs and source files.
//!
//! It only reads. No program is started, not even git, no link on the disk is followed, and nothing goes over
//! the network. What it finds is a suggestion: a person says whether it is true.

mod comments;
mod compare;
mod flat;
mod manifest;
mod seen;
mod source;
mod spec;
mod walk;

use std::path::PathBuf;

pub use lodestone_domain::FoundDraft;
use lodestone_domain::Id;

/// A project to look at.
#[derive(Debug, Clone)]
pub struct Place {
    /// Its id.
    pub id: Id,
    /// Its name, for the reasons.
    pub name: String,
    /// Its folder.
    pub root: PathBuf,
}

/// What was found between some projects.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The links, by project, kind and title.
    pub links: Vec<FoundDraft>,
    /// The projects whose folder could not be read at all.
    pub unread: Vec<Id>,
    /// What was left out, in words for the user.
    pub notes: Vec<String>,
}

/// Looks for links between projects. It can take seconds, and must not run where others wait for it.
pub fn find(places: &[Place]) -> Found {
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
        let (seen, notes) = seen::look(place, &roots);
        found.notes.extend(notes);
        all.push(seen);
    }
    found.links = compare::links(&all);
    found
}
