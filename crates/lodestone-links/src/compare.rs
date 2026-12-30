//! Puts together what several projects say.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use lodestone_domain::{Confidence, FoundDraft, LinkKind};

use crate::manifest::{is_manifest, Package};
use crate::named::Named;
use crate::seen::{Seen, Stated};
use crate::service::is_named_after;
use crate::source::{place_of, Paths};
use crate::spec::Api;
use crate::walk::{ending, CONFIG, SOURCE};

/// So many paths of an API must be called. One alone, such as `/users`, can be of any API.
const MIN_PATHS: usize = 2;

/// Most names that a reason lists.
const MAX_LISTED: usize = 3;

/// Paths that nearly every server has. They say nothing about whose it is.
const EVERYWHERE: [&str; 12] = [
    "health", "healthz", "metrics", "version", "status", "ping", "ready", "readyz", "live",
    "livez", "info", "login",
];

pub(crate) fn says_nothing(path: &str) -> bool {
    EVERYWHERE.contains(&path.trim_matches('/').to_lowercase().as_str())
}

/// Every link between the projects, by project, kind and title.
pub(crate) fn links(all: &[Seen]) -> Vec<FoundDraft> {
    let mut links = vec![];
    let named = Named::new(all);
    for user in all {
        for giver in all.iter().filter(|g| g.id != user.id) {
            let mut found = Found {
                giver,
                user,
                links: vec![],
            };
            found.packages(all);
            found.files(all);
            found.calls();
            found.addresses(all);
            found.events();
            found.settings(&named);
            found.kept_for();
            found.services(&named);
            links.append(&mut found.links);
        }
    }
    links.sort_by(|a, b| {
        let order = |l: &FoundDraft| {
            (
                l.from_id.clone(),
                l.to_id.clone(),
                l.kind.as_str(),
                l.title.clone(),
            )
        };
        order(a).cmp(&order(b))
    });
    links
}

/// What a link is called when one project keeps settings of another one, whatever tool reads them.
const SHARED_SETTINGS: &str = "Shared settings";

/// The links from one project to another.
struct Found<'a> {
    giver: &'a Seen,
    user: &'a Seen,
    links: Vec<FoundDraft>,
}

impl<'a> Found<'a> {
    /// `sure` is high when the files name the other project's thing itself, and medium when only names fit.
    fn add(&mut self, sure: Confidence, kind: LinkKind, key: &str, title: &str, why: &str) {
        let draft = FoundDraft {
            from_id: self.giver.id.clone(),
            to_id: self.user.id.clone(),
            kind,
            key: key.to_owned(),
            title: title.to_owned(),
            why: why.to_owned(),
            confidence: sure,
        }
        .plain();
        // The first reason is enough.
        let is_there = |l: &FoundDraft| l.kind == kind && l.key == draft.key;
        if !draft.title.is_empty() && !self.links.iter().any(is_there) {
            self.links.push(draft);
        }
    }

    fn packages(&mut self, all: &[Seen]) {
        let user = self.user;
        let here = user.uses.iter().map(|used| (used, Confidence::High));
        let elsewhere = user.uses_elsewhere.iter();
        // The other branch can be older than what is in the folder.
        let elsewhere = elsewhere.map(|used| (used, Confidence::Medium));
        for ((used, place), sure) in here.chain(elsewhere) {
            // A name that several projects give can be of any of them, and one's own comes first.
            let mut givers = all.iter().filter(|p| gives(p, used).is_some());
            let (Some(first), None) = (givers.next(), givers.next()) else {
                continue;
            };
            let Some((package, _)) = gives(self.giver, used) else {
                continue;
            };
            if first.id == self.giver.id {
                let title = package.title();
                let why = format!("{} uses {title} in {place}.", self.user.name);
                self.add(sure, LinkKind::Library, &title.to_lowercase(), &title, &why);
            }
        }
        self.join_packages();
    }

    /// One link for many packages. Nobody wants to decide about each part of a library that comes as a whole.
    fn join_packages(&mut self) {
        let count = self.links.len();
        if count <= MAX_LISTED {
            return;
        }
        let first = self.links.swap_remove(0);
        self.links.clear();
        let title = format!("{count} packages of {}", self.giver.name);
        let why = format!(
            "{} It uses {} more packages of {}.",
            first.why,
            count - 1,
            self.giver.name
        );
        self.add(first.confidence, LinkKind::Library, "", &title, &why);
    }

    /// Paths from one project into the folder of the other one.
    fn files(&mut self, all: &[Seen]) {
        let (giver, user) = (self.giver, self.user);
        for out in &user.outside {
            // One project can stand inside another one: the innermost has the file.
            let owners = all.iter().filter(|p| out.target.starts_with(&p.root));
            let owner = owners.max_by_key(|p| p.root.as_os_str().len());
            if owner.is_none_or(|o| o.id != giver.id) {
                continue;
            }
            let Some((path, is_folder)) = on_disk(&giver.root, &out.target) else {
                continue;
            };
            let tell = |verb: &str| {
                let what = if path.is_empty() {
                    giver.name.clone()
                } else {
                    format!("{path} of {}", giver.name)
                };
                format!("{} {verb} {what} in {}.", user.name, out.place)
            };
            if let Some(api) = giver.apis.iter().find(|api| api.file == path) {
                self.api(Confidence::High, api, &tell("reads"));
            } else if is_folder || is_manifest(&path) {
                if is_manifest(&out.file) || is_code(&out.file) {
                    self.code(&tell("uses"));
                }
            } else if is_code(&path) {
                self.code(&tell("imports"));
            } else if is_config(&path) {
                self.add(
                    Confidence::High,
                    LinkKind::SharedConfig,
                    &path,
                    &path,
                    &tell("reads"),
                );
            }
        }
    }

    /// Code that is used by its place on the disk. A package that is known by its name says more.
    fn code(&mut self, why: &str) {
        if !self.links.iter().any(|l| l.kind == LinkKind::Library) {
            let title = self.giver.name.clone();
            self.add(Confidence::High, LinkKind::Library, "", &title, why);
        }
    }

    fn api(&mut self, sure: Confidence, api: &Api, why: &str) {
        let title = match api.title.trim() {
            "" => format!("API of {}", self.giver.name),
            title => title.to_owned(),
        };
        self.add(sure, LinkKind::Api, &title.to_lowercase(), &title, why);
    }

    fn calls(&mut self) {
        let user = self.user;
        let own = Paths::new(
            user.apis
                .iter()
                .flat_map(|api| &api.paths)
                .map(String::as_str),
        );
        let calls = user.calls.iter().map(|(call, file)| (place_of(call), file));
        let calls: Vec<_> = calls
            .filter(|((_, path), _)| own.of(path).is_none())
            .collect();
        for api in self.own_apis() {
            let paths = api.paths.iter().map(String::as_str);
            let paths = Paths::new(paths.filter(|path| !says_nothing(path)));
            let mut called: BTreeMap<&str, &str> = BTreeMap::new();
            for ((host, path), file) in &calls {
                // At the address of somebody else it is the API of somebody else.
                if host.is_some_and(|host| !api.hosts.iter().any(|own| own == host)) {
                    continue;
                }
                if let Some(path) = paths.of(path) {
                    called.entry(path).or_insert(file.as_str());
                }
            }
            if called.len() < MIN_PATHS {
                continue;
            }
            let paths = listed(&called.keys().copied().collect::<Vec<_>>());
            let file = called.values().next().copied().unwrap_or_default();
            let why = format!("{} calls {paths} in {file}.", user.name);
            self.api(Confidence::Medium, api, &why);
        }
    }

    /// The APIs that the giver describes and serves. When its own source files name the address of one, it calls that
    /// too, and only has the description of somebody else's API.
    fn own_apis(&self) -> Vec<&'a Api> {
        let giver = self.giver;
        let is_called = |api: &&Api| api.hosts.iter().any(|h| giver.called_hosts.contains(h));
        giver.apis.iter().filter(|api| !is_called(api)).collect()
    }

    fn addresses(&mut self, all: &[Seen]) {
        for api in self.own_apis() {
            for host in &api.hosts {
                let has_it = |p: &&Seen| p.apis.iter().any(|a| a.hosts.contains(host));
                if all.iter().filter(has_it).count() > 1 {
                    continue;
                }
                if let Some(file) = self.user.hosts.get(host) {
                    let why = format!("{} uses the address {host} in {file}.", self.user.name);
                    self.api(Confidence::High, api, &why);
                }
            }
        }
    }

    fn events(&mut self) {
        let (giver, user) = (self.giver, self.user);
        let sent = giver.sends.iter();
        let both: Vec<_> = sent
            .filter_map(|(name, from)| Some((name.as_str(), from, user.listens.get(name)?)))
            .collect();
        let Some((_, from, to)) = both.first() else {
            return;
        };
        let names: Vec<&str> = both.iter().map(|(name, _, _)| *name).collect();
        let more = names.len().saturating_sub(MAX_LISTED);
        let mut title = names[..names.len() - more].join(", ");
        if more > 0 {
            title = format!("{title} and {more} more");
        }
        let why = format!(
            "{} sends {} in {from}, and {} listens in {to}.",
            giver.name,
            listed(&names),
            user.name
        );
        // One link for all events between the two, so that a new one is no new question.
        self.add(Confidence::Medium, LinkKind::Events, "", &title, &why);
    }

    /// The settings of its services that the other project keeps for a Spring Cloud Config server.
    fn settings(&mut self, named: &Named<'_>) {
        let is_here =
            |giver: &Seen, user: &Seen| giver.id == self.giver.id && user.id == self.user.id;
        let mut all = named.settings.iter().filter(|s| is_here(s.giver, s.user));
        let Some(first) = all.next() else { return };
        let more = match all.count() {
            0 => String::new(),
            n => format!(" There are {n} more such files."),
        };
        let why = format!(
            "{} is \"{}\" in {}, and {} has {} for it.{more}",
            first.user.name, first.service, first.said_in, first.giver.name, first.file
        );
        // Three things say so: the name that only this project has, that it asks a config server, and the file with that name.
        self.add(
            Confidence::High,
            LinkKind::SharedConfig,
            "",
            SHARED_SETTINGS,
            &why,
        );
    }

    /// Files with the name of this project where another one says how things run, such as `billing-api/values.yaml` and
    /// `k8s/billing-api.yaml`. That is the same for every language and tool.
    fn kept_for(&mut self) {
        let (giver, user) = (self.giver, self.user);
        // An everyday word, such as "web", is a folder in many projects.
        let is_inside = user.root.starts_with(&giver.root);
        if is_inside || !user.name.contains(['-', '_']) {
            return;
        }
        let is_about = |path: &&String| {
            is_named_after(path, &user.name)
                || path.split('/').rev().skip(1).any(|f| f == user.name)
        };
        let Some(file) = giver.runs.iter().find(is_about) else {
            return;
        };
        let why = format!(
            "{} has {file}, which has the name of {}.",
            giver.name, user.name
        );
        self.add(
            Confidence::Medium,
            LinkKind::SharedConfig,
            "",
            SHARED_SETTINGS,
            &why,
        );
    }

    /// Services of the other project that are called by their name. When its API is known, that says more.
    fn services(&mut self, named: &Named<'_>) {
        if self.links.iter().any(|l| l.kind == LinkKind::Api) {
            return;
        }
        let is_here =
            |giver: &Seen, user: &Seen| giver.id == self.giver.id && user.id == self.user.id;
        let calls = named.calls.iter().filter(|c| is_here(c.giver, c.user));
        let mut called: BTreeMap<&str, &str> = BTreeMap::new();
        for call in calls {
            called.entry(call.service).or_insert(&call.place);
        }
        let Some(place) = called.values().next() else {
            return;
        };
        let names: Vec<&str> = called.keys().copied().collect();
        let (names, word) = match names.len() {
            1 => (names[0].to_owned(), "service"),
            _ => (listed(&names), "services"),
        };
        let why = format!("{} calls the {word} {names} in {place}.", self.user.name);
        self.add(Confidence::Medium, LinkKind::Api, "", &names, &why);
    }
}

/// The package of a project that another one uses, with the file that says so.
pub(crate) fn gives<'a>(project: &'a Seen, used: &Package) -> Option<&'a Stated> {
    let mut given = project.gives.iter();
    given.find(|(package, _)| package == used)
}

pub(crate) fn is_code(path: &str) -> bool {
    SOURCE.contains(&ending(path))
}

fn is_config(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    CONFIG.contains(&ending(path)) || name.starts_with(".env")
}

/// The names as a sentence has them.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] if names.len() <= MAX_LISTED => {
            format!("{} and {last}", first.join(", "))
        }
        _ => format!(
            "{} and {} more",
            names[..MAX_LISTED].join(", "),
            names.len() - MAX_LISTED
        ),
    }
}

/// What an import leaves out at the end of a path.
const LEFT_OUT: [&str; 9] = [
    ".ts",
    ".tsx",
    ".d.ts",
    ".js",
    ".jsx",
    ".mjs",
    ".vue",
    "/index.ts",
    "/index.js",
];

/// The path of a file or folder that is there, below `root`, and whether it is a folder. A path that names a file
/// without its ending is taken for the file.
pub(crate) fn on_disk(root: &Path, target: &Path) -> Option<(String, bool)> {
    let path = target.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    let kind = |path: &str| fs::symlink_metadata(root.join(path)).ok();
    let is_file = |path: &str| kind(path).is_some_and(|m| m.is_file());
    if is_file(&path) {
        return Some((path, false));
    }
    let mut tried: BTreeSet<String> = LEFT_OUT.iter().map(|end| format!("{path}{end}")).collect();
    // TypeScript names the file that will be made of the one that is there.
    tried.extend(path.strip_suffix(".js").map(|stem| format!("{stem}.ts")));
    if let Some(found) = tried.into_iter().find(|path| is_file(path)) {
        return Some((found, false));
    }
    kind(&path).filter(|m| m.is_dir()).map(|_| (path, true))
}
