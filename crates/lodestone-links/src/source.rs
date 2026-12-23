//! What source files say about other projects: the paths they call, the events they send, and the files they name.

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
    pattern(r#"["'`](?:https?://[^/"'`\s]+|\$\{[^}"'`]{0,80}\})?(/[^"'`\s?#]{2,200})"#)
});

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

/// The paths that stand in quotes, such as `/v2/invoices/${id}`.
pub(crate) fn called(text: &str) -> impl Iterator<Item = &str> {
    all(&CALLED, text)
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

/// Whether a path of an API is what a source file calls. The call can have more in front, such as `/v2`.
/// The answer is how many parts agree, counting the fixed ones.
pub(crate) fn fits(path: &[&str], call: &[&str]) -> Option<(usize, usize)> {
    let more = call.len().checked_sub(path.len())?;
    if more > MAX_BEFORE {
        return None;
    }
    let mut fixed = 0;
    for (wanted, given) in path.iter().zip(&call[more..]) {
        if is_open(wanted) {
            continue;
        }
        if wanted != given {
            return None;
        }
        fixed += 1;
    }
    (fixed > 0).then_some((path.len(), fixed))
}

/// Most parts that stand before a path of the API, such as `/api/billing/v2`.
const MAX_BEFORE: usize = 3;

/// The parts of a path, for [`fits`].
pub(crate) fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// Whether a part of a path is filled in, as in `/invoices/{id}`.
fn is_open(part: &str) -> bool {
    part.starts_with(['{', ':', '<'])
}
