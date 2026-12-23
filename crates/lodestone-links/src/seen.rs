//! What the files of one project say.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use lodestone_domain::Id;

use crate::comments::without_comments;
use crate::manifest::{self, is_manifest, Package};
use crate::spec::{self, Api};
use crate::walk::{ending, walk, SOURCE};
use crate::{source, Place};

/// Most paths and names that are kept of one project. A real one has far fewer.
const MAX_KEPT: usize = 20_000;

/// A path that leads out of the project.
#[derive(Debug)]
pub(crate) struct Outside {
    /// The file that names it.
    pub(crate) file: String,
    pub(crate) target: PathBuf,
}

/// A package, and the file that says so.
pub(crate) type Stated = (Package, String);

/// What was seen in a project.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    pub(crate) gives: Vec<Stated>,
    pub(crate) uses: Vec<Stated>,
    pub(crate) apis: Vec<Api>,
    /// What it calls, sends and listens for, and which computers it knows, each with the first file.
    pub(crate) calls: BTreeMap<String, String>,
    pub(crate) hosts: BTreeMap<String, String>,
    /// The computers that its source files name. An API that runs on one of them is not its own.
    pub(crate) called_hosts: BTreeSet<String>,
    pub(crate) sends: BTreeMap<String, String>,
    pub(crate) listens: BTreeMap<String, String>,
    pub(crate) outside: Vec<Outside>,
}

/// Reads a project. `roots` are the folders of all projects. The notes say what was left out.
pub(crate) fn look(place: &Place, roots: &[PathBuf]) -> (Seen, Vec<String>) {
    let mut seen = Seen {
        id: place.id.clone(),
        name: place.name.clone(),
        root: place.root.clone(),
        ..Default::default()
    };
    let mut gradle = Gradle::default();
    let mut broken = vec![];
    let mut notes = walk(&place.root, &place.name, roots, &mut |path, text| {
        let text = &without_comments(path, text);
        if is_manifest(path) {
            match manifest::read(path, text) {
                Ok(found) => seen.take(path, found, &mut gradle),
                Err(()) => broken.push(format!("{path} of {} is broken.", place.name)),
            }
        }
        seen.read(path, text);
    });
    notes.append(&mut broken);
    gradle.finish(&mut seen);
    (seen, notes)
}

/// A Gradle project says its group and its parts in different files.
#[derive(Default)]
struct Gradle {
    group: Option<String>,
    parts: Vec<(String, String)>,
}

impl Gradle {
    fn finish(self, seen: &mut Seen) {
        // A name such as "core" is in many projects: without a group it says nothing.
        let is_gradle = |(package, file): &Stated| {
            package.registry == manifest::Registry::Java && file.contains(".gradle")
        };
        if self.group.is_none() {
            seen.gives.retain(|given| !is_gradle(given));
        }
        for given in seen.gives.iter_mut().filter(|given| is_gradle(given)) {
            given.0.group.clone_from(&self.group);
        }
        let Some(group) = self.group else { return };
        for (name, file) in self.parts {
            let package = Package {
                registry: manifest::Registry::Java,
                group: Some(group.clone()),
                name,
            };
            seen.gives.push((package, file));
        }
    }
}

impl Seen {
    fn take(&mut self, path: &str, found: manifest::Manifest, gradle: &mut Gradle) {
        let with_file = |package: Package| (package, path.to_owned());
        self.gives.extend(found.gives.into_iter().map(with_file));
        self.uses.extend(found.uses.into_iter().map(with_file));
        gradle.group = gradle.group.take().or(found.group);
        let parts = found.parts.into_iter();
        gradle
            .parts
            .extend(parts.map(|name| (name, path.to_owned())));
    }

    fn read(&mut self, path: &str, text: &str) {
        keep(&mut self.hosts, source::hosts(text), path);
        for out in source::outside(text) {
            if let Some(target) = beside(&self.root.join(path), out) {
                if !target.starts_with(&self.root) && self.outside.len() < MAX_KEPT {
                    let file = path.to_owned();
                    self.outside.push(Outside { file, target });
                }
            }
        }
        if let Some(found) = spec::read(path, text) {
            self.apis.extend(found.api);
            keep(
                &mut self.sends,
                found.sends.iter().map(String::as_str),
                path,
            );
            keep(
                &mut self.listens,
                found.listens.iter().map(String::as_str),
                path,
            );
        }
        if SOURCE.contains(&ending(path)) && !is_manifest(path) {
            let served = source::without_routes(text);
            keep(&mut self.calls, source::called(&served), path);
            let hosts = source::hosts(text).map(str::to_owned);
            let room = MAX_KEPT.saturating_sub(self.called_hosts.len());
            self.called_hosts.extend(hosts.take(room));
            keep(&mut self.sends, source::sent(text), path);
            keep(&mut self.listens, source::heard(text), path);
        }
    }
}

fn keep<'a>(kept: &mut BTreeMap<String, String>, names: impl Iterator<Item = &'a str>, path: &str) {
    for name in names {
        if kept.len() < MAX_KEPT && !kept.contains_key(name) {
            kept.insert(name.to_owned(), path.to_owned());
        }
    }
}

/// Where `path` leads from the folder of `file`, without asking the disk.
fn beside(file: &Path, path: &str) -> Option<PathBuf> {
    let mut at = file.parent()?.to_owned();
    for part in Path::new(path).components() {
        match part {
            Component::ParentDir => {
                if !at.pop() {
                    return None;
                }
            }
            Component::Normal(name) => at.push(name),
            _ => {}
        }
    }
    Some(at)
}
