//! What the files of one project say.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use lodestone_domain::Id;

use crate::comments::without_comments;
use crate::fits::{is_settings, routes_in, says_settings, FileText};
use crate::lines::Lines;
use crate::manifest::{self, is_manifest, Package};
use crate::service;
use crate::spec::{self, Api};
use crate::walk::{ending, walk, SOURCE};
use crate::{source, BranchFile, Place};

/// Most paths and names that are kept of one project. A real one has far fewer.
const MAX_KEPT: usize = 20_000;

/// A path that leads out of the project.
#[derive(Debug)]
pub(crate) struct Outside {
    /// The file that names it.
    pub(crate) file: String,
    /// The file with the line.
    pub(crate) place: String,
    pub(crate) target: PathBuf,
}

/// A package, and where that is said.
pub(crate) type Stated = (Package, String);

/// What was seen in a project.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) root: PathBuf,
    /// Whether every file of it could be read. Only then can it be said that something is gone.
    pub(crate) is_whole: bool,
    pub(crate) gives: Vec<Stated>,
    pub(crate) uses: Vec<Stated>,
    /// What it uses only on another branch that its people share.
    pub(crate) uses_elsewhere: Vec<Stated>,
    pub(crate) apis: Vec<Api>,
    /// What it calls, sends and listens for, and which computers it knows, each with the first file.
    pub(crate) calls: BTreeMap<String, String>,
    /// The routes that its source files serve.
    pub(crate) serves: BTreeMap<String, String>,
    /// The files that say which settings it needs or keeps. Only read when somebody asks for them.
    pub(crate) texts: Vec<FileText>,
    pub(crate) hosts: BTreeMap<String, String>,
    /// The computers that its source files name. An API that runs on one of them is not its own.
    pub(crate) called_hosts: BTreeSet<String>,
    pub(crate) sends: BTreeMap<String, String>,
    pub(crate) listens: BTreeMap<String, String>,
    pub(crate) outside: Vec<Outside>,
    /// What its services are called, and the services that it calls, each with the places that say so.
    pub(crate) services: BTreeMap<String, String>,
    pub(crate) asks: BTreeMap<String, Vec<String>>,
    /// Files that can be the settings of a service.
    pub(crate) settings: Vec<String>,
    /// Files that say how something is set or run, for every tool.
    pub(crate) runs: Vec<String>,
    /// Whether a Spring Cloud Config server gives it settings.
    pub(crate) has_config_server: bool,
}

/// Reads a project. `roots` are the folders of all projects. The notes say what was left out. `has_texts` keeps what the
/// files with settings say, to compare them.
pub(crate) fn look(place: &Place, roots: &[PathBuf], has_texts: bool) -> (Seen, Vec<String>) {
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
                Ok(found) => seen.take(path, text, found, &mut gradle),
                Err(()) => broken.push(format!("{path} of {} is broken.", place.name)),
            }
        }
        seen.read(path, text);
        if has_texts && seen.texts.len() < MAX_KEPT && says_settings(path, text) {
            seen.texts.push(FileText {
                path: path.to_owned(),
                text: text.to_string(),
            });
        }
    });
    notes.append(&mut broken);
    gradle.finish(&mut seen);
    for file in &place.branches {
        seen.take_elsewhere(file);
    }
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
    fn take(&mut self, path: &str, text: &str, found: manifest::Manifest, gradle: &mut Gradle) {
        let with_file = |package: Package| (package, path.to_owned());
        self.gives.extend(found.gives.into_iter().map(with_file));
        self.uses.extend(with_lines(path, text, found.uses));
        gradle.group = gradle.group.take().or(found.group);
        let parts = found.parts.into_iter();
        gradle
            .parts
            .extend(parts.map(|name| (name, path.to_owned())));
    }

    /// Takes over what a build file on another branch uses. A broken one there is no matter for the user now.
    fn take_elsewhere(&mut self, BranchFile { branch, path, text }: &BranchFile) {
        let text = without_comments(path, text);
        let Ok(found) = manifest::read(path, &text) else {
            return;
        };
        let used = with_lines(path, &text, found.uses);
        let on = |(package, place)| (package, format!("{place} on the branch {branch}"));
        self.uses_elsewhere.extend(used.into_iter().map(on));
    }

    fn read_services(&mut self, path: &str, text: &str) {
        // What a package is built from says nothing about how it runs.
        if is_settings(path) && !is_manifest(path) && self.runs.len() < MAX_KEPT {
            self.runs.push(path.to_owned());
        }
        let found = service::read(path, text);
        let mut lines = Lines::new(path, text);
        for name in found.own {
            let place = lines.place(&name);
            self.services.entry(name).or_insert(place);
        }
        for name in found.called {
            let place = lines.place(&name);
            let places = self.asks.entry(name).or_default();
            // More than one: in a project that keeps the settings of others, each file is about another one.
            if places.len() < MAX_KEPT && places.last() != Some(&place) {
                places.push(place);
            }
        }
        self.has_config_server |= found.has_config_server;
        if found.is_settings && self.settings.len() < MAX_KEPT {
            self.settings.push(path.to_owned());
        }
    }

    fn read(&mut self, path: &str, text: &str) {
        self.read_services(path, text);
        let mut lines = Lines::new(path, text);
        keep(&mut self.hosts, source::hosts(text), &mut lines);
        for out in source::outside(text) {
            if let Some(target) = beside(&self.root.join(path), out) {
                if !target.starts_with(&self.root) && self.outside.len() < MAX_KEPT {
                    self.outside.push(Outside {
                        file: path.to_owned(),
                        place: lines.place(out),
                        target,
                    });
                }
            }
        }
        if let Some(found) = spec::read(path, text) {
            self.apis.extend(found.api);
            keep(
                &mut self.sends,
                found.sends.iter().map(String::as_str),
                &mut lines,
            );
            keep(
                &mut self.listens,
                found.listens.iter().map(String::as_str),
                &mut lines,
            );
        }
        if SOURCE.contains(&ending(path)) && !is_manifest(path) {
            for (route, place) in routes_in(path, text) {
                if self.serves.len() < MAX_KEPT {
                    self.serves.entry(route).or_insert(place);
                }
            }
            let served = source::without_routes(text);
            keep(&mut self.calls, source::called(&served), &mut lines);
            let hosts = source::hosts(text).map(str::to_owned);
            let room = MAX_KEPT.saturating_sub(self.called_hosts.len());
            self.called_hosts.extend(hosts.take(room));
            keep(&mut self.sends, source::sent(text), &mut lines);
            keep(&mut self.listens, source::heard(text), &mut lines);
        }
    }
}

/// Each package with the file and the line that names it.
fn with_lines(path: &str, text: &str, packages: Vec<Package>) -> Vec<Stated> {
    let mut lines = Lines::new(path, text);
    let with_line = |package: Package| {
        let place = lines.place(&package.name);
        (package, place)
    };
    packages.into_iter().map(with_line).collect()
}

/// Keeps the names that are new, each with its place.
fn keep<'a>(
    kept: &mut BTreeMap<String, String>,
    names: impl Iterator<Item = &'a str>,
    lines: &mut Lines<'_>,
) {
    for name in names {
        if kept.len() < MAX_KEPT && !kept.contains_key(name) {
            kept.insert(name.to_owned(), lines.place(name));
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
