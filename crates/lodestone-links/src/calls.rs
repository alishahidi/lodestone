//! What stands behind a link: every use of the other project, with the file and the line, and whether it still fits.
//!
//! "Does not fit" is only said of something that was there at an earlier look and is gone now. What was never seen on the
//! other side is "not sure", because an address or a name can be put together while a program runs.

use std::collections::BTreeMap;

use lodestone_domain::links::LinkCall;
use lodestone_domain::walk::FitState;
use lodestone_domain::LinkKind;

use crate::compare::{gives, is_code, on_disk, says_nothing};
use crate::fits::{self, is_settings, Sides};
use crate::manifest::is_manifest;
use crate::seen::Seen;
use crate::source::{place_of, Paths};

/// Most uses that are kept of one link.
const MAX_CALLS: usize = 200;

/// The uses behind one link. `known` is what was seen at the last look.
pub(crate) fn between(
    giver: &Seen,
    user: &Seen,
    kind: LinkKind,
    known: &[LinkCall],
    others: &[&Seen],
) -> Vec<LinkCall> {
    // What has a place was there once, also when it could not be looked up the last time.
    let known = known
        .iter()
        .filter(|c| c.state != FitState::Unclear || c.there.is_some());
    let mut look = Look {
        giver,
        user,
        others,
        known: known.map(|c| (c.name.as_str(), c)).collect(),
        found: BTreeMap::new(),
    };
    match kind {
        LinkKind::Library => look.packages(),
        LinkKind::Api => look.routes(),
        LinkKind::Events => look.events(),
        LinkKind::SharedConfig => look.settings(),
    }
    if kind != LinkKind::Events {
        look.files(kind == LinkKind::Library);
    }
    let mut all: Vec<LinkCall> = look.found.into_values().collect();
    // What does not fit first.
    all.sort_by_key(|c| match c.state {
        FitState::Missing => 0,
        FitState::Unclear => 1,
        FitState::Has => 2,
    });
    all.truncate(MAX_CALLS);
    all.into_iter().map(LinkCall::plain).collect()
}

struct Look<'a> {
    giver: &'a Seen,
    user: &'a Seen,
    /// The other projects of this look.
    others: &'a [&'a Seen],
    /// What was there at the last look, or is missing since then.
    known: BTreeMap<&'a str, &'a LinkCall>,
    found: BTreeMap<String, LinkCall>,
}

impl Look<'_> {
    fn add(
        &mut self,
        name: &str,
        place: &str,
        state: FitState,
        there: Option<&str>,
        words: String,
    ) {
        let new = || LinkCall {
            name: name.to_owned(),
            place: place.to_owned(),
            there: there.map(str::to_owned),
            state,
            words,
        };
        self.found.entry(name.to_owned()).or_insert_with(new);
    }

    fn has(&mut self, name: &str, place: &str, there: &str) {
        let words = format!("{} has {name}.", self.giver.name);
        self.add(name, place, FitState::Has, Some(there), words);
    }

    /// Says that something is gone, when it was there before. Otherwise `unsure` is said, if there is anything to say.
    fn has_not(&mut self, name: &str, place: &str, unsure: Option<String>) {
        if let Some(before) = self.known.get(name) {
            let there = before.there.clone();
            if !self.giver.is_whole {
                // It can be in the part that was not read. The place is kept for the next look.
                let words = format!(
                    "Not all of {} could be read, so it is not sure that it still has {name}.",
                    self.giver.name
                );
                self.add(name, place, FitState::Unclear, there.as_deref(), words);
                return;
            }
            let words = format!(
                "{} uses {name}, and {} does not have it any more.",
                self.user.name, self.giver.name
            );
            self.add(name, place, FitState::Missing, there.as_deref(), words);
        } else if let Some(words) = unsure {
            self.add(name, place, FitState::Unclear, None, words);
        }
    }

    fn packages(&mut self) {
        let (giver, user) = (self.giver, self.user);
        for (used, place) in &user.uses {
            let title = used.title();
            match gives(giver, used) {
                Some((_, there)) => self.has(&title, place, there),
                None => self.has_not(&title, place, None),
            }
        }
    }

    /// Files that are named by their place on the disk.
    fn files(&mut self, is_library: bool) {
        let (giver, user) = (self.giver, self.user);
        for out in &user.outside {
            let Ok(path) = out.target.strip_prefix(&giver.root) else {
                continue;
            };
            let path = path.to_string_lossy();
            let name = if path.is_empty() {
                giver.name.as_str()
            } else {
                &*path
            };
            match on_disk(&giver.root, &out.target) {
                Some((there, is_folder)) => {
                    let is_code = is_folder || is_code(&there) || is_manifest(&there);
                    if is_code == is_library {
                        self.has(name, &out.place, &there);
                    }
                }
                None => self.has_not(name, &out.place, None),
            }
        }
    }

    fn routes(&mut self) {
        let (giver, user) = (self.giver, self.user);
        let mut routes: BTreeMap<&str, &str> = BTreeMap::new();
        // Of an API that it calls itself it only has the description.
        let own_apis = giver
            .apis
            .iter()
            .filter(|api| !api.hosts.iter().any(|h| giver.called_hosts.contains(h)));
        for api in own_apis {
            routes.extend(api.paths.iter().map(|p| (p.as_str(), api.file.as_str())));
        }
        // The line in the code says more than the file with the description.
        routes.extend(giver.serves.iter().map(|(p, at)| (p.as_str(), at.as_str())));
        routes.retain(|path, _| !says_nothing(path));
        let now = Paths::new(routes.keys().copied());
        let before = Paths::new(self.known.keys().copied().filter(|n| n.starts_with('/')));
        let own = user.apis.iter().flat_map(|api| &api.paths);
        let own = Paths::new(own.chain(user.serves.keys()).map(String::as_str));
        for (call, place) in &user.calls {
            let (host, path) = place_of(call);
            // At the address of somebody else it is the API of somebody else.
            let is_theirs =
                |host: &str| giver.apis.iter().any(|a| a.hosts.iter().any(|h| h == host));
            if own.of(path).is_some() || host.is_some_and(|host| !is_theirs(host)) {
                continue;
            }
            if let Some(route) = now.of(path) {
                self.has(route, place, routes.get(route).copied().unwrap_or_default());
            } else if let Some(route) = before.of(path) {
                let by_other = self
                    .others
                    .iter()
                    .find(|o| o.id != giver.id && o.id != user.id && serves(o, path));
                match by_other {
                    // Then the call can be meant for that one, and was never one of this project.
                    Some(other) => {
                        let words = format!(
                            "{} calls {path}. {} has such a route, and {} does not any more.",
                            user.name, other.name, giver.name
                        );
                        self.add(route, place, FitState::Unclear, None, words);
                    }
                    None => self.has_not(route, place, None),
                }
            } else if routes.keys().any(|route| is_near(route, path)) {
                let words = format!(
                    "{} calls {path}. No such route was found in {}.",
                    user.name, giver.name
                );
                self.has_not(path, place, Some(words));
            }
        }
        for (service, places) in &user.asks {
            let place = places.first().map_or("", String::as_str);
            match giver.services.get(service) {
                Some(there) => self.has(service, place, there),
                None => self.has_not(service, place, None),
            }
        }
    }

    fn events(&mut self) {
        let (giver, user) = (self.giver, self.user);
        let first = |name: &str| name.split(['.', ':']).next().map(str::to_owned);
        for (name, place) in &user.listens {
            if let Some(there) = giver.sends.get(name) {
                self.has(name, place, there);
                continue;
            }
            let is_near = giver.sends.keys().any(|sent| first(sent) == first(name));
            let words = format!(
                "{} listens for {name}. {} was not seen to send it.",
                user.name, giver.name
            );
            self.has_not(name, place, is_near.then_some(words));
        }
    }

    fn settings(&mut self) {
        let (giver, user) = (self.giver, self.user);
        let settings = |files: &[fits::FileText]| {
            let all = files.iter().filter(|f| is_settings(&f.path));
            all.cloned().collect::<Vec<_>>()
        };
        let sides = Sides {
            project: &user.name,
            before: &[],
            after: &user.texts,
            own: &settings(&user.texts),
            other: &settings(&giver.texts),
            // Every place counts.
            branch: "",
        };
        let Some(fits) = fits::compare(&giver.id, &giver.name, &sides) else {
            // It keeps nothing for this project any more. What it had is gone, if it is still wanted.
            let wanted = fits::names_wanted(&user.texts);
            let known: Vec<&LinkCall> = self.known.values().copied().collect();
            for call in known {
                if wanted.contains(&fits::plain(&call.name)) {
                    self.has_not(&call.name, &call.place, None);
                }
            }
            return;
        };
        for fit in fits {
            match (fit.state, fit.there) {
                (FitState::Has, there) => {
                    let there = there.unwrap_or_default();
                    self.add(
                        &fit.name,
                        &fit.place,
                        FitState::Has,
                        Some(&there).filter(|t| !t.is_empty()).map(String::as_str),
                        fit.words,
                    );
                }
                // It is named there, but without a value.
                (_, Some(there)) => self.add(
                    &fit.name,
                    &fit.place,
                    FitState::Unclear,
                    Some(&there),
                    fit.words,
                ),
                // A gateway can let a route through under another name, so a route is never missing here.
                (_, None) if fit.name.starts_with('/') => {
                    self.add(&fit.name, &fit.place, FitState::Unclear, None, fit.words);
                }
                (_, None) => {
                    let words = format!("{} was not found in {}.", fit.name, giver.name);
                    self.has_not(&fit.name, &fit.place, Some(words));
                }
            }
        }
    }
}

/// Whether a project answers this path.
fn serves(project: &Seen, path: &str) -> bool {
    let described = project.apis.iter().flat_map(|api| &api.paths);
    let all = described.chain(project.serves.keys()).map(String::as_str);
    Paths::new(all).of(path).is_some()
}

/// Whether two paths begin with the same word, behind parts that many have, such as `/api/v2`.
fn is_near(route: &str, call: &str) -> bool {
    let word = |path: &str| {
        let mut parts = path.split('/').filter(|part| {
            let is_version = part
                .strip_prefix('v')
                .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
            !part.is_empty() && *part != "api" && !is_version
        });
        parts.next().map(str::to_owned)
    };
    let word_of_route = word(route).filter(|w| !w.starts_with(['{', ':', '<']));
    word_of_route.is_some() && word_of_route == word(call)
}
