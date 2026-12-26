//! What files say about services: what a project calls itself, which services it calls, and which files are the
//! settings of a service.

use std::sync::LazyLock;

use regex::Regex;

use crate::flat::{self, Entry};
use crate::source::pattern;
use crate::walk::{ending, SOURCE};

/// Names that many projects give themselves. They say nothing about whose it is.
const COMMON: [&str; 12] = [
    "app",
    "application",
    "api",
    "server",
    "service",
    "backend",
    "frontend",
    "web",
    "gateway",
    "demo",
    "main",
    "localhost",
];

/// The ends of a file name that say for which place the settings are.
pub(crate) const PROFILES: [&str; 14] = [
    "default",
    "dev",
    "development",
    "docker",
    "k8s",
    "local",
    "prod",
    "production",
    "qa",
    "stage",
    "staging",
    "test",
    "uat",
    "preprod",
];

/// `lb://billing-api` of a gateway, and `http://billing-api:8080`. An address with a dot is not one of a service.
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?m)\b(?:lb|https?)://([A-Za-z][A-Za-z0-9-]*)(?::\d|[/"'`}\s,;)]|$)"#)
});

static FEIGN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"@FeignClient\s*\(\s*(?:"([\w-]+)"|(?:[^)]{0,300}?[\s,(])??(?:name|value)\s*=\s*"([\w-]+)")"#,
    )
});

/// What one file says about services.
#[derive(Debug, Default)]
pub(crate) struct Services {
    /// What the project calls itself.
    pub(crate) own: Vec<String>,
    /// The services that it calls.
    pub(crate) called: Vec<String>,
    /// Whether it gets its settings from a Spring Cloud Config server.
    pub(crate) has_config_server: bool,
    /// Whether the file can be the settings of a service.
    pub(crate) is_settings: bool,
}

fn is_yaml(path: &str) -> bool {
    matches!(ending(path), "yaml" | "yml")
}

pub(crate) fn properties(text: &str) -> Vec<Entry> {
    let lines = text.lines().filter_map(|line| line.split_once(['=', ':']));
    let entries = lines.map(|(key, value)| (vec![key.trim().to_owned()], value.trim().to_owned()));
    entries.collect()
}

/// A name as it is written, or the one that counts when the environment has none: `${NAME:billing-api}`.
fn plain_name(value: &str) -> Option<&str> {
    let inside = value.strip_prefix("${").and_then(|v| v.strip_suffix('}'));
    let name = match inside {
        Some(inside) => inside.split_once(':')?.1,
        None => value,
    };
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    let says_something = !COMMON.contains(&name.to_lowercase().as_str());
    (!name.is_empty() && name.chars().all(is_plain) && says_something).then_some(name)
}

/// Reads a file without its comments.
pub(crate) fn read(path: &str, text: &str) -> Services {
    let mut found = Services::default();
    let is_source = SOURCE.contains(&ending(path));
    let entries = match ending(path) {
        "properties" => properties(text),
        _ if is_yaml(path) => flat::yaml(text),
        _ if is_source => vec![],
        _ => return found,
    };
    let addresses = ADDRESS.captures_iter(text).filter_map(|c| c.get(1));
    found.called = addresses.map(|name| name.as_str().to_owned()).collect();
    if is_source {
        let clients = FEIGN.captures_iter(text);
        let names = clients.filter_map(|c| c.get(1).or(c.get(2)));
        found.called.extend(names.map(|n| n.as_str().to_owned()));
        return found;
    }
    found.has_config_server = text.contains("configserver:");
    // How something is deployed often has the name of the service too.
    let is_other = |key: &str| ["apiVersion", "services", "openapi", "swagger"].contains(&key);
    found.is_settings = !entries.iter().any(|(path, _)| is_other(&path[0]));
    for (keys, value) in &entries {
        let key = keys.join(".");
        if key == "spring.application.name" {
            found.own.extend(plain_name(value).map(str::to_owned));
        }
        found.has_config_server |= key.starts_with("spring.cloud.config");
    }
    if is_compose(path) {
        found.own.extend(built_here(&entries));
    }
    found
}

fn is_compose(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    is_yaml(path) && (name.starts_with("compose") || name.starts_with("docker-compose"))
}

/// The services of a compose file that are built from the project itself. Others only run beside it.
fn built_here(entries: &[Entry]) -> Vec<String> {
    let mut names: Vec<&String> = vec![];
    let mut others: Vec<&String> = vec![];
    for (keys, value) in entries {
        let [services, name, build, ..] = keys.as_slice() else {
            continue;
        };
        if services == "services" && build == "build" {
            let list = match value.contains("..") {
                true => &mut others,
                false => &mut names,
            };
            list.push(name);
        }
    }
    let own = names.into_iter().filter(|name| !others.contains(name));
    let mut own: Vec<String> = own
        .filter_map(|n| plain_name(n))
        .map(str::to_owned)
        .collect();
    own.dedup();
    own
}

/// Whether a file is named after a service, as a config server looks for it: `billing-api.yml` and
/// `billing-api-prod.properties`.
pub(crate) fn is_named_after(path: &str, service: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let Some(rest) = stem.strip_prefix(service) else {
        return false;
    };
    let profile = rest.strip_prefix('-').unwrap_or(rest);
    rest.is_empty() || (rest.starts_with('-') && PROFILES.contains(&profile))
}
