//! Secrets do not belong into the library: its files are committed, and it is shared as a pack.

use lodestone_context::secrets::{is_likely_name, is_secret, mask};
use lodestone_domain::{ItemBody, ItemFile, McpServer};

/// A shorter value of a name such as `NEXT_TOKEN` is an ordinary word too often.
const MIN_VALUE: usize = 8;

/// Where an item holds a secret that can be told by its form, in words for the user. A value that comes
/// from the environment, such as `${TOKEN}`, is none.
pub fn find_secret(body: &ItemBody) -> Option<String> {
    let in_files = || {
        let bad = |f: &&ItemFile| is_secret(&f.path) || holds_secret(&f.text);
        let found = body.files().iter().find(bad);
        found.map(|f| format!("the file {}", f.path))
    };
    in_body(body).or_else(in_files)
}

fn in_body(body: &ItemBody) -> Option<String> {
    let in_text = |what: &str, text: &str| holds_secret(text).then(|| what.to_owned());
    match body {
        ItemBody::Rule { text, .. }
        | ItemBody::Instructions { text, .. }
        | ItemBody::Context { text, .. }
        | ItemBody::Template { text }
        | ItemBody::Request { text } => in_text("the text", text),
        ItemBody::Agent {
            description, text, ..
        }
        | ItemBody::Skill {
            description, text, ..
        }
        | ItemBody::Command {
            description, text, ..
        } => in_text("the description", description).or_else(|| in_text("the text", text)),
        ItemBody::Hook {
            command,
            known_failures,
            ..
        } => in_text("the command", command).or_else(|| in_text("the list", known_failures)),
        ItemBody::McpServer { server } => in_server(server),
    }
}

fn in_server(server: &McpServer) -> Option<String> {
    let values = match server {
        McpServer::Stdio { command, args, env } => {
            if holds_secret(&format!("{command} {}", args.join(" "))) {
                return Some("the command".into());
            }
            env
        }
        McpServer::Http { url, headers } | McpServer::Sse { url, headers } => {
            if holds_secret(url) {
                return Some("the address".into());
            }
            headers
        }
    };
    let found = values
        .iter()
        .find(|(name, value)| is_secret_value(name, value));
    found.map(|(name, _)| format!("the value of {name}"))
}

/// Whether the value of a header, or of a name in the environment, is a secret.
pub(crate) fn is_secret_value(name: &str, value: &str) -> bool {
    // As one word, so that its name counts too.
    let word = value.split_whitespace().collect::<Vec<_>>().join("-");
    let lower = name.to_lowercase();
    let lets_in = ["authorization", "cookie", "x-api-key", "x-auth-token"]
        .iter()
        .any(|header| lower.ends_with(header));
    // `Bearer ${TOKEN}` has nothing but the name of the method.
    let rest = without_names(value);
    let rest = rest
        .trim()
        .trim_start_matches(|c: char| c.is_ascii_alphabetic());
    holds_secret(value)
        || holds_secret(&format!("{}={word}", name.replace('-', "_")))
        || (lets_in && !rest.trim().is_empty())
        || (is_likely_name(name) && without_names(value).trim().len() >= MIN_VALUE)
}

/// Whether a text holds a secret that can be told by its form. A place that is filled in later is none.
pub fn holds_secret(text: &str) -> bool {
    let text = without_names(text);
    mask(&text) != text
}

/// A text without the places that are filled in later: `${TOKEN}`, `$TOKEN`, `{token}` and `<token>`.
/// Of `${TOKEN:-value}` the value stays.
fn without_names(text: &str) -> String {
    let mut left = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['$', '{', '<']) {
        left.push_str(&rest[..at]);
        rest = &rest[at..];
        match place_at(rest) {
            Some((length, value)) => {
                left.push_str(value);
                rest = &rest[length..];
            }
            None => {
                let first = rest.chars().next().map_or(0, char::len_utf8);
                left.push_str(&rest[..first]);
                rest = &rest[first..];
            }
        }
    }
    left.push_str(rest);
    left
}

/// How long the place at the start of a text is, and the value it brings along.
fn place_at(text: &str) -> Option<(usize, &str)> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    if let Some(inner) = text.strip_prefix("${") {
        let inner = &inner[..inner
            .find(['}', '\n'])
            .filter(|end| inner[*end..].starts_with('}'))?];
        let value = inner.split_once(":-").map_or("", |(_, value)| value);
        return Some((inner.len() + 3, value));
    }
    if let Some(name) = text.strip_prefix('$') {
        let end = name.find(|c: char| !is_name(c) || matches!(c, '-' | '.'));
        let end = end.unwrap_or(name.len());
        return (end > 0).then_some((end + 1, ""));
    }
    let close = if text.starts_with('{') { '}' } else { '>' };
    let inner = text[1..].trim_start_matches('{');
    let end = inner.find(|c: char| !is_name(c) && c != ' ')?;
    let doubled = text.len() - 1 - inner.len();
    let closing = &inner[end..];
    let closed = closing.len() - closing.trim_start_matches(close).len();
    (end > 0 && closed > doubled).then_some((1 + doubled + end + doubled + 1, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn text(text: &str) -> ItemBody {
        ItemBody::Request { text: text.into() }
    }

    fn header(name: &str, value: &str) -> ItemBody {
        ItemBody::McpServer {
            server: McpServer::Http {
                url: "https://mcp.acme.test".into(),
                headers: BTreeMap::from([(name.to_owned(), value.to_owned())]),
            },
        }
    }

    #[test]
    fn a_place_for_a_secret_is_no_secret() {
        for fine in [
            "POST {baseUrl}/invoices\nAuthorization: Bearer {token}\n\n{ \"lines\": [] }",
            "DB_PASSWORD=${DB_PASSWORD} make test",
            "DB_PASSWORD=$DB_PASSWORD make test",
            "DB_PASSWORD=<your password>",
            "password={{password}}",
            "psql postgres://app:${DB_PASSWORD}@localhost/db",
            "Never print a password. Costs $ 5 {a, b < c",
            "${unfinished",
            "ü$ü{ü<ü",
        ] {
            assert_eq!(find_secret(&text(fine)), None, "{fine}");
        }
    }

    #[test]
    fn a_secret_is_found_wherever_it_stands() {
        let key = format!("ghp_{}", "a1".repeat(12));
        for bad in [
            format!("Use {key} for it."),
            "DB_PASSWORD=hunter2 make test".to_owned(),
            "DB_PASSWORD=${DB_PASSWORD:-hunter2}".to_owned(),
            "postgres://app:hunter2@localhost/db".to_owned(),
        ] {
            assert_eq!(
                find_secret(&text(&bad)).as_deref(),
                Some("the text"),
                "{bad}"
            );
        }
        let hook = ItemBody::Hook {
            event: "Stop".into(),
            matcher: String::new(),
            command: format!("TOKEN={key} ./report"),
            timeout_secs: None,
            status_message: String::new(),
            known_failures: String::new(),
            files: vec![],
        };
        assert_eq!(find_secret(&hook).as_deref(), Some("the command"));
        let skill = |path: &str, text: &str| ItemBody::Skill {
            description: "For releases".into(),
            tags: vec![],
            text: "Go.".into(),
            files: vec![ItemFile {
                path: path.into(),
                text: text.into(),
                executable: false,
            }],
        };
        assert_eq!(find_secret(&skill("notify.py", "print(1)")), None);
        let bad = [
            skill("notify.py", &format!("k = '{key}'")),
            skill(".env", ""),
        ];
        let places = bad.map(|b| find_secret(&b).unwrap());
        assert_eq!(places, ["the file notify.py", "the file .env"]);
    }

    #[test]
    fn a_header_that_lets_somebody_in_comes_from_the_environment() {
        for fine in ["${AUTH}", "Bearer ${TOKEN}", "Basic ${A}"] {
            assert_eq!(find_secret(&header("Authorization", fine)), None, "{fine}");
        }
        assert_eq!(find_secret(&header("X-Team", "billing 2")), None);
        for (name, value) in [
            ("Authorization", "Bearer 12345"),
            ("X-Api-Key", "0815"),
            ("Client-Secret", "abc def"),
        ] {
            let expected = format!("the value of {name}");
            assert_eq!(find_secret(&header(name, value)), Some(expected));
        }
    }
}
