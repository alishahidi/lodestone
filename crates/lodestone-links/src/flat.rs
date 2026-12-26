//! JSON and YAML as a list of paths with their values. That is all that is needed of an API spec, and it cannot
//! grow the way a real YAML document can. Of YAML it reads what tools write: one key on each line.

use serde_json::Value;

/// The keys down to a value, and the value. A key with something below it has an empty one.
pub(crate) type Entry = (Vec<String>, String);

/// How many keys a path has at most. What is deeper is left out.
const MAX_KEYS: usize = 4;

/// Stands for a place in a list.
pub(crate) const ITEM: &str = "-";

pub(crate) fn json(value: &Value) -> Vec<Entry> {
    let mut all = vec![];
    add_json(value, &mut vec![], &mut all);
    all
}

fn add_json(value: &Value, path: &mut Vec<String>, all: &mut Vec<Entry>) {
    if !path.is_empty() {
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Object(_) | Value::Array(_) | Value::Null => String::new(),
            other => other.to_string(),
        };
        all.push((path.clone(), text));
    }
    if path.len() == MAX_KEYS {
        return;
    }
    let mut below = |key: &str, value: &Value| {
        path.push(key.to_owned());
        add_json(value, path, all);
        path.pop();
    };
    match value {
        Value::Object(fields) => fields.iter().for_each(|(key, value)| below(key, value)),
        Value::Array(items) => items.iter().for_each(|value| below(ITEM, value)),
        _ => {}
    }
}

pub(crate) fn yaml(text: &str) -> Vec<Entry> {
    yaml_to(text, MAX_KEYS)
}

/// [`yaml`] with paths of at most `max_keys` keys.
pub(crate) fn yaml_to(text: &str, max_keys: usize) -> Vec<Entry> {
    let mut all = vec![];
    // The keys above a line, with how far each one is moved in.
    let mut above: Vec<(usize, String)> = vec![];
    // A text over several lines goes on as long as they are moved in more than this.
    let mut long_text: Option<usize> = None;
    for line in text.lines() {
        let mut rest = line.trim_start_matches(' ');
        let mut indent = line.len() - rest.len();
        if rest.trim().is_empty() || rest.starts_with('#') || rest.starts_with("---") {
            continue;
        }
        if long_text.is_some_and(|from| indent > from) {
            continue;
        }
        long_text = None;
        while let Some(item) = rest.strip_prefix("- ") {
            // A list can stand as far left as the key above it.
            while above
                .last()
                .is_some_and(|(at, key)| *at > indent || (*at == indent && key == ITEM))
            {
                above.pop();
            }
            above.push((indent, ITEM.to_owned()));
            let inner = item.trim_start_matches(' ');
            indent += rest.len() - inner.len();
            rest = inner;
        }
        let Some((key, value)) = key_and_value(rest) else {
            continue;
        };
        while above.last().is_some_and(|(at, _)| *at >= indent) {
            above.pop();
        }
        if value.starts_with(['|', '>']) {
            long_text = Some(indent);
        }
        above.push((indent, key));
        if above.len() <= max_keys {
            let path = above.iter().map(|(_, key)| key.clone()).collect();
            all.push((path, value));
        }
    }
    all
}

fn key_and_value(line: &str) -> Option<(String, String)> {
    let (key, rest) = match line.chars().next()? {
        quote @ ('"' | '\'') => {
            let (key, rest) = line[1..].split_once(quote)?;
            (key, rest.trim_start().strip_prefix(':')?)
        }
        _ => match line.split_once(": ") {
            Some(found) => found,
            None => (line.trim_end().strip_suffix(':')?, ""),
        },
    };
    Some((key.trim().to_owned(), plain_value(rest)))
}

/// A value without its quotes and without a comment behind it.
fn plain_value(text: &str) -> String {
    let text = text.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = text.strip_prefix(quote) {
            return inner.split(quote).next().unwrap_or_default().to_owned();
        }
    }
    let text = text.split(" #").next().unwrap_or_default();
    text.trim_end().to_owned()
}
