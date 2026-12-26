//! Projects that know each other only by the name of a service: the files of a config server, and calls to a service.

use std::collections::HashMap;

use crate::seen::Seen;
use crate::service::is_named_after;

/// A file with the settings of a service that another project has.
pub(crate) struct Settings<'a> {
    /// Who has the file.
    pub(crate) giver: &'a Seen,
    /// Whose service it is.
    pub(crate) user: &'a Seen,
    /// The name of the service, and where the project says it.
    pub(crate) service: &'a str,
    pub(crate) said_in: &'a str,
    pub(crate) file: &'a str,
}

/// A call to a service of another project.
pub(crate) struct Call<'a> {
    pub(crate) giver: &'a Seen,
    pub(crate) user: &'a Seen,
    pub(crate) service: &'a str,
    /// Where it stands, for people.
    pub(crate) place: String,
}

/// What the names say about all projects.
pub(crate) struct Named<'a> {
    pub(crate) settings: Vec<Settings<'a>>,
    pub(crate) calls: Vec<Call<'a>>,
}

impl<'a> Named<'a> {
    pub(crate) fn new(all: &'a [Seen]) -> Self {
        let services = services(all);
        let settings: Vec<_> = all.iter().flat_map(|p| settings_in(p, &services)).collect();
        let calls = all.iter().flat_map(|p| calls_in(p, &services, &settings));
        let calls = calls.collect();
        Self { settings, calls }
    }
}

/// Each service with its project and the place that names it. A name that two projects have is nobody's.
type Services<'a> = HashMap<&'a str, Option<(&'a Seen, &'a str)>>;

fn services(all: &[Seen]) -> Services<'_> {
    let mut services = Services::new();
    for project in all {
        for (name, place) in &project.services {
            let known = services
                .entry(name.as_str())
                .or_insert(Some((project, place.as_str())));
            if known.is_some_and(|(other, _)| other.id != project.id) {
                *known = None;
            }
        }
    }
    services
}

fn settings_in<'a>(giver: &'a Seen, services: &Services<'a>) -> Vec<Settings<'a>> {
    let mut found = vec![];
    let known = services
        .iter()
        .filter_map(|(name, of)| Some((*name, (*of)?)));
    for (service, (user, said_in)) in known {
        if user.id == giver.id || !user.has_config_server {
            continue;
        }
        let files = giver.settings.iter();
        found.extend(
            files
                .filter(|f| is_named_after(f, service))
                .map(|file| Settings {
                    giver,
                    user,
                    service,
                    said_in,
                    file,
                }),
        );
    }
    found.sort_by_key(|s| (s.file, s.service));
    found
}

fn calls_in<'a>(
    holder: &'a Seen,
    services: &Services<'a>,
    settings: &[Settings<'a>],
) -> Vec<Call<'a>> {
    let own: Vec<_> = settings
        .iter()
        .filter(|s| s.giver.id == holder.id)
        .collect();
    let mut calls = vec![];
    for (service, places) in &holder.asks {
        let Some(Some((giver, _))) = services.get(service.as_str()) else {
            continue;
        };
        for place in places {
            // What stands in the settings of a service is done by that service, and not by who keeps the file.
            let file = place
                .rsplit_once(':')
                .map_or(place.as_str(), |(file, _)| file);
            let (user, place) = match own.iter().find(|s| s.file == file) {
                Some(of) => (of.user, format!("{place} of {}", holder.name)),
                None if own.is_empty() => (holder, place.clone()),
                None => continue,
            };
            if user.id != giver.id {
                calls.push(Call {
                    giver,
                    user,
                    service: service.as_str(),
                    place,
                });
            }
        }
    }
    calls
}
