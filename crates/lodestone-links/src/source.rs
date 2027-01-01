//! What source files say about other projects: the paths they call, the events they send, and the files they name.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use regex::Regex;

/// Builds a pattern that is written in this file.
pub(crate) fn pattern(text: &str) -> Regex {
    match Regex::new(text) {
        Ok(regex) => regex,
        Err(e) => unreachable!("a pattern of Lodestone is wrong: {e}"),
    }
}

/// An address in quotes, or the end of one.
static CALLED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"["'`]((?:https?://[^/"'`\s]+)?(?:\$\{[^}"'`]{0,80}\})?/[^"'`\s?#]{2,200})"#)
});

/// Where a project says which paths it serves itself: `app.get('/health', ...)`, `@GetMapping("/health")`,
/// `@app.route("/health")`. Who calls `api.get('/health')` is no server.
static ROUTES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?x)
        (?: \b(?:app|router|server|routes?|mux|engine|blueprint|bp|fastify|http|r|e)\.
            (?i:get|post|put|patch|delete|options|head|all|any|use|route|handle|handlefunc)
            \s*\(\s* ["'`][^"'`\n]{0,200}["'`] \s*, \s* [^{\s]
          | \.route\s*\(\s* ["'`][^"'`\n]{0,200}["'`]
          | @(?:\w+\.)+(?:get|post|put|patch|delete|route|websocket)\s*\(\s* ["'][^"'\n]{0,200}["']
          | @(?:Get|Post|Put|Patch|Delete|Head|All|Controller|Path|(?:Get|Post|Put|Patch|Delete|Request)Mapping)
            \s*\((?:\s*(?:value|path)\s*=)?\s*\{?\s* ["'`][^"'`\n]{0,200}["'`]
        )"#,
    )
});

/// Marks a Java interface that calls another project, with the same words that a server has.
const CLIENTS: [&str; 3] = ["@FeignClient", "@HttpExchange", "@RegisterRestClient"];

static HOST: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"https?://([A-Za-z0-9](?:[A-Za-z0-9-]*\.)+[A-Za-z]{2,24})\b"));

/// The name of an event has at least two parts. A single word is too often something else.
const EVENT: &str =
    r#"\s*(?:<[^<>()]{0,60}>)?\([^"'`;)]{0,60}["'`]([A-Za-z][\w-]*(?:[.:][\w-]+)+)["'`]"#;

static SENDS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?i)\b(?:\w*(?:publish|emit|produce|dispatch)\w*|send\w*){EVENT}"
    ))
});

static LISTENS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?i)\b(?:\w*(?:subscribe|consume|listen|eventpattern|messagepattern)\w*|on|once){EVENT}"
    ))
});

static OUTSIDE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:\.\./)+[\w@.-]+(?:/[\w@.-]+)*"));

fn all<'a>(regex: &'static Regex, text: &'a str) -> impl Iterator<Item = &'a str> {
    let names = regex.captures_iter(text);
    names.filter_map(|c| c.get(1).map(|m| m.as_str()))
}

/// The addresses that stand in quotes, such as `/v2/invoices/${id}` and `https://billing.acme.example/v2/invoices`.
pub(crate) fn called(text: &str) -> impl Iterator<Item = &str> {
    all(&CALLED, text)
}

/// Whether a file calls another project with the words of a server.
pub(crate) fn is_client(text: &str) -> bool {
    CLIENTS.iter().any(|client| text.contains(client))
}

/// A text without the paths that the project serves itself.
pub(crate) fn without_routes(text: &str) -> Cow<'_, str> {
    if is_client(text) {
        return Cow::Borrowed(text);
    }
    ROUTES.replace_all(text, " ")
}

/// The path of an address that is called, and the computer when it is a known one on the internet. `http://billing:8080`
/// and `${BASE}` say nothing about whose it is.
pub(crate) fn place_of(call: &str) -> (Option<&str>, &str) {
    let Some((_, address)) = call.split_once("://") else {
        let base = call.find('}').filter(|_| call.starts_with("${"));
        return (None, &call[base.map_or(0, |end| end + 1)..]);
    };
    let (host, path) = address.split_at(address.find('/').unwrap_or(address.len()));
    (
        hosts(call).next().filter(|known| host.starts_with(known)),
        path,
    )
}

/// The computers that addresses in the text lead to.
pub(crate) fn hosts(text: &str) -> impl Iterator<Item = &str> {
    all(&HOST, text)
}

/// The computer of one address.
pub(crate) fn host_of(address: &str) -> Option<String> {
    hosts(address).next().map(str::to_owned)
}

/// The events that somebody sends.
pub(crate) fn sent(text: &str) -> impl Iterator<Item = &str> {
    all(&SENDS, text)
}

/// The events that somebody listens for.
pub(crate) fn heard(text: &str) -> impl Iterator<Item = &str> {
    all(&LISTENS, text)
}

/// The paths that lead up and out of a folder, such as `../../shared-lib/src/money`.
pub(crate) fn outside(text: &str) -> impl Iterator<Item = &str> {
    OUTSIDE.find_iter(text).map(|m| m.as_str())
}

/// The paths of APIs, to look up what a source file calls. The call can have more in front, such as `/v2`.
#[derive(Debug, Default)]
pub(crate) struct Paths<'a> {
    /// By which parts are fixed, and then by what stands there. Comparing each call with each path takes minutes for a
    /// large API.
    shapes: BTreeMap<Vec<bool>, HashMap<Vec<&'a str>, &'a str>>,
}

/// Most ways to mix fixed and open parts. A real API has a handful.
const MAX_SHAPES: usize = 200;

impl<'a> Paths<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        let mut all = Self::default();
        for path in paths {
            let parts = parts(path);
            let shape: Vec<bool> = parts.iter().map(|part| !is_open(part)).collect();
            let has_room = all.shapes.len() < MAX_SHAPES || all.shapes.contains_key(&shape);
            // Without a fixed part it would be every call.
            if !has_room || !shape.contains(&true) {
                continue;
            }
            let fixed = parts.into_iter().filter(|part| !is_open(part)).collect();
            all.shapes.entry(shape).or_default().insert(fixed, path);
        }
        all
    }

    /// The path that a call is for: the longest one that fits, and of those the one with the most fixed parts.
    pub(crate) fn of(&self, call: &str) -> Option<&'a str> {
        let call = parts(call);
        let fitting = self.shapes.iter().filter_map(|(shape, paths)| {
            let more = call.len().checked_sub(shape.len())?;
            if more > MAX_BEFORE {
                return None;
            }
            let given = shape.iter().zip(&call[more..]);
            let fixed: Vec<&str> = given
                .filter(|(is_fixed, _)| **is_fixed)
                .map(|(_, part)| *part)
                .collect();
            Some(((shape.len(), fixed.len()), *paths.get(&fixed)?))
        });
        fitting.max().map(|(_, path)| path)
    }
}

/// Most parts that stand before a path of the API, such as `/api/billing/v2`.
const MAX_BEFORE: usize = 3;

fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// Whether a part of a path is filled in, as in `/invoices/{id}`.
fn is_open(part: &str) -> bool {
    part.starts_with(['{', ':', '<'])
}
