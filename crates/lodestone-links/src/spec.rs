//! What a project says about its API and its events in an OpenAPI or AsyncAPI file.

use serde_json::Value;

use crate::flat::{self, Entry, ITEM};
use crate::source::host_of;
use crate::walk::ending;

/// An API that a project describes.
#[derive(Debug, Clone)]
pub(crate) struct Api {
    pub(crate) title: String,
    /// Where it runs.
    pub(crate) hosts: Vec<String>,
    /// Its paths, such as `/invoices/{id}`.
    pub(crate) paths: Vec<String>,
    /// The file that describes it.
    pub(crate) file: String,
}

/// What a file describes.
#[derive(Debug, Default)]
pub(crate) struct Spec {
    pub(crate) api: Option<Api>,
    pub(crate) sends: Vec<String>,
    pub(crate) listens: Vec<String>,
}

/// Reads a file, when it is a spec.
pub(crate) fn read(path: &str, text: &str) -> Option<Spec> {
    let is_spec = |word: &str| text.contains(word);
    if !["openapi", "swagger", "asyncapi"].into_iter().any(is_spec) {
        return None;
    }
    let all = match ending(path) {
        "json" => flat::json(&serde_json::from_str::<Value>(text).ok()?),
        "yaml" | "yml" => flat::yaml(text),
        _ => return None,
    };
    let has = |name: &str| {
        all.iter()
            .any(|(path, _)| path.len() == 1 && path[0] == name)
    };
    if has("asyncapi") {
        return Some(events(&all));
    }
    if !has("openapi") && !has("swagger") {
        return None;
    }
    let title = value(&all, &["info", "title"]).unwrap_or_default();
    let mut hosts: Vec<String> = value(&all, &["host"]).into_iter().collect();
    let mut paths = vec![];
    for (path, text) in &all {
        match path.as_slice() {
            [servers, item, url] if servers == "servers" && item == ITEM && url == "url" => {
                hosts.extend(host_of(text));
            }
            [first, path] if first == "paths" && path.starts_with('/') => paths.push(path.clone()),
            _ => {}
        }
    }
    let api = Api {
        title,
        hosts,
        paths,
        file: path.to_owned(),
    };
    Some(Spec {
        api: Some(api),
        ..Default::default()
    })
}

fn value(all: &[Entry], path: &[&str]) -> Option<String> {
    let found = all.iter().find(|(p, _)| p == path);
    found.map(|(_, v)| v.clone()).filter(|v| !v.is_empty())
}

fn events(all: &[Entry]) -> Spec {
    let mut spec = Spec::default();
    for (path, text) in all {
        match path.as_slice() {
            // In version 2 an operation says what the others can do.
            [channels, name, what] if channels == "channels" && what == "subscribe" => {
                spec.sends.push(name.clone());
            }
            [channels, name, what] if channels == "channels" && what == "publish" => {
                spec.listens.push(name.clone());
            }
            // From version 3 on it says what the project itself does.
            [operations, name, action] if operations == "operations" && action == "action" => {
                let Some(event) = channel(all, name) else {
                    continue;
                };
                match text.as_str() {
                    "send" => spec.sends.push(event),
                    "receive" => spec.listens.push(event),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    spec
}

/// The name of the channel that an operation uses.
fn channel(all: &[Entry], operation: &str) -> Option<String> {
    let link = value(all, &["operations", operation, "channel", "$ref"])?;
    let id = link.strip_prefix("#/channels/")?;
    value(all, &["channels", id, "address"]).or_else(|| Some(id.to_owned()))
}
