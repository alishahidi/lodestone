//! What must not leave this computer with a pack: secrets, and names that only mean something here. It
//! looks for more than the check of an item does, because a pack goes to other people.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use lodestone_context::secrets::{find, is_likely_name};
use lodestone_domain::ItemBody;
use lodestone_files::read_own;
use serde::Serialize;
use serde_json::Value;

use crate::secret::{holds_secret, is_secret_value};

/// What was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// A key, a password or a token.
    Secret,
    /// A value from an `.env` file of a project.
    EnvValue,
    /// A computer that only this network knows.
    PrivateHost,
    /// The user's own folder, which has their name in it.
    HomeFolder,
}

impl FindingKind {
    /// What stands in its place.
    fn placeholder(self) -> &'static str {
        match self {
            Self::Secret => "${SECRET}",
            Self::EnvValue => "${VALUE}",
            Self::PrivateHost => "${HOST}",
            Self::HomeFolder => "~",
        }
    }
}

/// One place that must not go into a pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Finding {
    /// What it is.
    pub kind: FindingKind,
    /// The name of the item.
    pub item: String,
    /// Where in the item: its text, a field, or a file.
    pub place: String,
    /// The line there, from 1.
    pub line: u32,
}

/// Values that are only known here.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// From the `.env` files of the projects.
    values: Vec<String>,
    /// The user's own folder.
    home: Option<String>,
}

/// A shorter value is an ordinary word too often.
const MIN_VALUE: usize = 8;

/// Hosts behind these are on a network of their own.
const PRIVATE_ENDS: [&str; 6] = [
    ".internal",
    ".corp",
    ".lan",
    ".intranet",
    ".local",
    ".home.arpa",
];

/// What an address of a computer begins with. After `vscode://` stands something else.
const SCHEMES: [&str; 17] = [
    "http",
    "https",
    "ws",
    "wss",
    "ssh",
    "git",
    "ftp",
    "smb",
    "ldap",
    "ldaps",
    "postgres",
    "postgresql",
    "mysql",
    "mongodb",
    "redis",
    "amqp",
    "kafka",
];

impl Known {
    /// Reads the `.env` files at the top of these projects. Their values never leave this struct.
    pub fn read(projects: &[&Path]) -> Self {
        let mut values = Vec::new();
        for project in projects {
            let entries = std::fs::read_dir(project).into_iter().flatten().flatten();
            for entry in entries {
                let name = entry.file_name();
                if !name.to_string_lossy().starts_with(".env") {
                    continue;
                }
                // Often a link to one file for several projects. Its text goes nowhere.
                let text = read_own(&entry.path()).unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "the values of this file are not looked for");
                    None
                });
                let text = text.unwrap_or_default();
                values.extend(text.lines().filter_map(secret_value));
            }
        }
        // The longest first: another one can be a part of it.
        values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        values.dedup();
        let home = std::env::home_dir().map(|home| home.to_string_lossy().into_owned());
        Self {
            values,
            home: home.filter(|home| home.len() > 3),
        }
    }
}

/// The value of a line in an `.env` file, when it can be a secret. `NODE_ENV=production` is none.
fn secret_value(line: &str) -> Option<String> {
    let line = line.trim();
    let (name, value) = line
        .strip_prefix("export ")
        .unwrap_or(line)
        .split_once('=')?;
    let value = value.trim();
    let quoted = ['"', '\''].into_iter().find_map(|quote| {
        let inside = value.strip_prefix(quote)?;
        Some(inside.split(quote).next().unwrap_or(inside))
    });
    // A comment begins after a space.
    let value = quoted.unwrap_or_else(|| value.split(" #").next().unwrap_or(value).trim());
    let name = name.trim();
    let has = |test: fn(&char) -> bool| value.chars().any(|c| test(&c));
    let is_random = value.len() >= 16
        && has(char::is_ascii_digit)
        && has(char::is_ascii_alphabetic)
        && !value.contains(char::is_whitespace);
    let lower = name.to_lowercase();
    let is_named = is_likely_name(name) || lower.ends_with("key");
    let fits = value.len() >= MIN_VALUE && !name.starts_with('#');
    (fits && (is_named || is_random)).then(|| value.to_owned())
}

/// Looks through an item. Gives what was found, and the item with a placeholder in each of these places.
pub(super) fn scan(name: &str, body: &ItemBody, known: &Known) -> (Vec<Finding>, ItemBody) {
    let mut found = Vec::new();
    let mut value = serde_json::to_value(body).unwrap_or_default();
    walk(&mut value, "", &mut |place, field, text| {
        let is_named = matches!(place, "env" | "headers");
        if is_named && is_secret_value(field, text) {
            found.push((FindingKind::Secret, format!("the value of {field}"), 1));
            let name = field.to_uppercase().replace('-', "_");
            return format!("${{{name}}}");
        }
        let place = match (place, field) {
            ("", field) => field.to_owned(),
            (_, field) if is_named => format!("the value of {field}"),
            ("files", path) => path.to_owned(),
            (_, field) => field.to_owned(),
        };
        let (places, cleaned) = clean(text, known);
        found.extend(
            places
                .into_iter()
                .map(|(kind, line)| (kind, place.clone(), line)),
        );
        cleaned
    });
    let finding = |(kind, place, line)| Finding {
        kind,
        item: name.to_owned(),
        place,
        line,
    };
    let cleaned = match found.is_empty() {
        true => body.clone(),
        // Only texts changed, so it can be read again.
        false => serde_json::from_value(value).unwrap_or_else(|_| body.clone()),
    };
    (found.into_iter().map(finding).collect(), cleaned)
}

/// Gives every text to `change`, with the place around it and the name of its field. A file is named by its
/// path.
fn walk(value: &mut Value, place: &str, change: &mut dyn FnMut(&str, &str, &str) -> String) {
    match value {
        Value::Object(fields) => {
            let path = fields
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_owned);
            for (field, value) in fields.iter_mut() {
                // These say what it is, and where it goes. In the environment they are names like any other.
                let says_what = match place {
                    "" => ["kind", "event", "file"].contains(&field.as_str()),
                    "server" => field == "type",
                    _ => false,
                };
                if says_what {
                    continue;
                }
                let field = match &path {
                    Some(_) if place == "files" && field == "path" => continue,
                    Some(path) if place == "files" => path,
                    _ => field,
                };
                match value {
                    Value::String(text) => *text = change(place, field, text),
                    other => walk(other, field, change),
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                match value {
                    Value::String(text) => *text = change("", place, text),
                    other => walk(other, place, change),
                }
            }
        }
        _ => {}
    }
}

/// Where something stands in a text, with its line, and the text without it.
fn clean(text: &str, known: &Known) -> (Vec<(FindingKind, u32)>, String) {
    let mut spans: BTreeMap<usize, (usize, FindingKind)> = BTreeMap::new();
    let mut add = |span: Range<usize>, kind| {
        let overlaps = |(start, (end, _)): (&usize, &(usize, FindingKind))| {
            span.start < *end && *start < span.end
        };
        if !spans.iter().any(overlaps) {
            spans.insert(span.start, (span.end, kind));
        }
    };
    for span in find(text) {
        if is_real(text, &span) {
            add(span, FindingKind::Secret);
        }
    }
    for value in &known.values {
        for (at, _) in text.match_indices(value.as_str()) {
            add(at..at + value.len(), FindingKind::EnvValue);
        }
    }
    for span in private_hosts(text) {
        add(span, FindingKind::PrivateHost);
    }
    if let Some(home) = &known.home {
        for (at, _) in text.match_indices(home.as_str()) {
            let after = text[at + home.len()..].chars().next();
            // `/home/ann` is not the beginning of `/home/anna`.
            if after.is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))) {
                add(at..at + home.len(), FindingKind::HomeFolder);
            }
        }
    }
    let (mut found, mut cleaned, mut at) = (Vec::new(), String::new(), 0);
    for (start, (end, kind)) in spans {
        let line = text[..start].matches('\n').count() + 1;
        found.push((kind, u32::try_from(line).unwrap_or(u32::MAX)));
        cleaned.push_str(&text[at..start]);
        cleaned.push_str(kind.placeholder());
        at = end;
    }
    cleaned.push_str(&text[at..]);
    (found, cleaned)
}

/// Whether this is a secret, and not the place for one, such as `DB_PASSWORD=<your password>`.
fn is_real(text: &str, span: &Range<usize>) -> bool {
    let start = text[..span.start].rfind('\n').map_or(0, |at| at + 1);
    let end = text[span.end..]
        .find('\n')
        .map_or(text.len(), |at| span.end + at);
    let is_place = text[span.clone()].starts_with(['$', '{', '<'])
        && !holds_secret(&format!("password={}", &text[span.clone()]));
    !is_place && holds_secret(&text[start..end])
}

/// Names and numbers of computers that only a private network knows.
fn private_hosts(text: &str) -> Vec<Range<usize>> {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find(part).map(|n| at + n) {
        let end = text[start..]
            .find(|c| !part(c))
            .map_or(text.len(), |n| start + n);
        at = end;
        let host = text[start..end].trim_end_matches(['.', '-']);
        if is_private(&text[..start], host, &text[start + host.len()..]) {
            found.push(start..start + host.len());
        }
    }
    found
}

fn is_private(before: &str, host: &str, after: &str) -> bool {
    let numbers: Vec<Option<u8>> = host.split('.').map(|n| n.parse().ok()).collect();
    if let [Some(a), Some(b), Some(_), Some(_)] = numbers[..] {
        return a == 10 || (a, b) == (192, 168) || (a == 172 && (16..32).contains(&b));
    }
    // What stands before it: `https://`, `https://user@` or `git@`.
    let word = before
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or_default();
    let address = word.rfind("://").filter(|at| {
        // No `/` in between: it would be a path of that address.
        !word[at + 3..].contains('/') && (word.ends_with("://") || word.ends_with('@'))
    });
    let is_known = address.is_some_and(|at| {
        let letters = |c: char| !c.is_ascii_alphanumeric();
        let scheme = word[..at].rsplit(letters).next().unwrap_or_default();
        SCHEMES.contains(&scheme.to_lowercase().as_str())
    });
    let has_port = after
        .strip_prefix(':')
        .is_some_and(|port| port.starts_with(|c: char| c.is_ascii_digit()));
    let lower = host.to_lowercase();
    if PRIVATE_ENDS.iter().any(|end| lower.ends_with(end)) {
        // `com.acme.internal` is a package, and `settings.local` a file.
        return address.is_some() || has_port || word.ends_with('@');
    }
    // `app` in `postgres://app:password@db` is a person.
    let rest = after.split(|c: char| c == '/' || c.is_whitespace()).next();
    if rest.is_some_and(|rest| rest.contains('@')) {
        return false;
    }
    // `http://jenkins/`: no name without a dot is known everywhere.
    is_known && !host.is_empty() && !host.contains('.') && lower != "localhost"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known {
            values: vec!["Zq81-kkP2-vv09-xyzw".into()],
            home: Some("/home/ann".into()),
        }
    }

    fn cleaned(text: &str) -> String {
        clean(text, &known()).1
    }

    #[test]
    fn what_only_this_network_knows_is_found() {
        for (text, clean) in [
            ("https://wiki.acme.internal/x", "https://${HOST}/x"),
            ("ssh git@code.corp:team/x", "ssh git@${HOST}:team/x"),
            (
                "psql postgres://app:${PW}@db:5432/a",
                "psql postgres://app:${PW}@${HOST}:5432/a",
            ),
            (
                "curl http://jenkins:8080/job",
                "curl http://${HOST}:8080/job",
            ),
            ("db.acme.lan:5432 is ours.", "${HOST}:5432 is ours."),
            ("Ask 10.1.2.3, or 192.168.0.7.", "Ask ${HOST}, or ${HOST}."),
            (
                "cd /home/ann/work && ls /home/anna",
                "cd ~/work && ls /home/anna",
            ),
            ("key: Zq81-kkP2-vv09-xyzw", "key: ${VALUE}"),
            ("DB_PASSWORD=hunter2 make", "DB_PASSWORD=${SECRET} make"),
        ] {
            assert_eq!(cleaned(text), clean, "{text}");
            // What is clean stays clean.
            assert_eq!(cleaned(clean), clean, "{text}");
        }
    }

    #[test]
    fn ordinary_words_stay() {
        for text in [
            "import com.acme.internal.Money;",
            "Never commit settings.local.json or .env.local.",
            "http://localhost:5173 and https://acme.example/internal.local",
            "http://127.0.0.1:80, version 10.2.3, 172.40.0.1",
            "DB_PASSWORD=<your password> or ${DB_PASSWORD}",
            "Authorization: Bearer {{token}}",
            "{{host}}/v2 and https://${HOST}:80/x and vscode://file/x",
            "file:///srv/x and https:// and ://x",
        ] {
            assert_eq!(cleaned(text), text);
        }
    }

    #[test]
    fn the_values_of_env_files_are_told_from_settings() {
        for (line, value) in [
            ("API_TOKEN=abcdefgh", Some("abcdefgh")),
            ("export DB_PASSWORD='correct horse'", Some("correct horse")),
            ("SESSION=\"a1b2c3d4e5f6a7b8c9\"", Some("a1b2c3d4e5f6a7b8c9")),
            ("API_TOKEN=abcdefgh # from Bob", Some("abcdefgh")),
            ("API_TOKEN=\"abc # defgh\" # from Bob", Some("abc # defgh")),
            ("DB_PASS=correcthorse", Some("correcthorse")),
            ("NODE_ENV=production", None),
            ("API_KEY=short", None),
            ("# API_KEY=abcdefghij", None),
            ("PORT=8080", None),
        ] {
            assert_eq!(secret_value(line).as_deref(), value, "{line}");
        }
    }

    #[test]
    fn every_text_of_an_item_is_looked_at() {
        let body = serde_json::json!({
            "kind": "hook", "event": "Stop", "matcher": "", "command": "curl http://ci/ -H x",
            "timeout_secs": 5, "status_message": "", "known_failures": "a\nb http://ci/",
            "files": [{ "path": "x.sh", "text": "#!\n\nDB_PASSWORD=hunter2", "executable": true }],
        });
        let body: ItemBody = serde_json::from_value(body).unwrap();
        let (found, clean) = scan("Report", &body, &known());
        let places: Vec<_> = found.iter().map(|f| (f.place.as_str(), f.line)).collect();
        assert_eq!(places, [("command", 1), ("x.sh", 3), ("known_failures", 2)]);
        assert!(clean.files()[0].executable);
        assert_eq!(scan("Report", &clean, &known()), (vec![], clean));

        let body = serde_json::json!({ "kind": "mcp_server", "server": {
            "type": "http", "url": "https://mcp.acme.corp/x", "headers": { "X-Api-Key": "0815", "X-Team": "a" },
        }});
        let body: ItemBody = serde_json::from_value(body).unwrap();
        let (found, clean) = scan("Wiki", &body, &known());
        let kinds: Vec<_> = found.iter().map(|f| f.kind).collect();
        assert_eq!(kinds, [FindingKind::Secret, FindingKind::PrivateHost]);
        let json = serde_json::to_string(&clean).unwrap();
        assert!(
            json.contains("${X_API_KEY}") && json.contains("https://${HOST}/x"),
            "{json}"
        );
        assert_eq!(scan("Wiki", &clean, &known()).0, []);
    }
}
