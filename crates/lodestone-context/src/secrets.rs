//! Files that never reach a prompt, not even by name: they hold passwords, keys or certificates. And
//! the secrets that programs print.

use std::ops::Range;

/// Endings of keys, certificates and stores of them.
const ENDINGS: [&str; 25] = [
    "pem",
    "key",
    "p7b",
    "p7c",
    "p8",
    "p12",
    "pfx",
    "jks",
    "jceks",
    "keystore",
    "crt",
    "cer",
    "der",
    "csr",
    "ppk",
    "kdbx",
    "gpg",
    "pgp",
    "asc",
    "ovpn",
    "env",
    "tfvars",
    "tfstate",
    "kubeconfig",
    "htpasswd",
];

/// Endings of a copy. What was copied has its own ending before it.
const COPIES: [&str; 13] = [
    ".bak",
    ".backup",
    ".old",
    ".orig",
    ".save",
    ".copy",
    ".tmp",
    ".swp",
    ".dist",
    ".example",
    ".sample",
    ".template",
    "~",
];

/// Whole names of files that programs keep passwords and keys in.
const NAMES: [&str; 11] = [
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".htpasswd",
    ".pgpass",
    ".git-credentials",
    "credentials",
    "secrets",
    "kubeconfig",
    ".dockercfg",
];

/// Beginnings of the names of private keys: `id_rsa_deploy`.
const KEYS: [&str; 4] = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"];

/// Names of data files, without their ending, that say they hold secrets.
const STEMS: [&str; 15] = [
    "secret",
    "secrets",
    "credential",
    "credentials",
    "password",
    "passwords",
    "service-account",
    "service_account",
    "private-key",
    "private_key",
    "client-secret",
    "client_secret",
    "api-keys",
    "api_keys",
    "tfvars",
];

/// Endings of data files. `secrets.rs` is code about secrets, `secrets.yaml` holds them.
const DATA: [&str; 12] = [
    "json",
    "yaml",
    "yml",
    "toml",
    "ini",
    "txt",
    "csv",
    "xml",
    "properties",
    "conf",
    "cfg",
    "",
];

/// Folders with nothing else in them.
const FOLDERS: [&str; 4] = [".ssh", ".aws", ".gnupg", ".kube"];

/// What stands in a text in the place of a secret.
const HIDDEN: &str = "[hidden]";

/// Beginnings of the keys that well-known services give out.
const TOKENS: [&str; 14] = [
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
    "eyJ",
];
/// A shorter one is no key.
const MIN_TOKEN: usize = 16;

/// Ends of names whose value is a secret, as in `DB_PASSWORD=...`.
const SECRET_NAMES: [&str; 7] = [
    "password",
    "passwd",
    "secret",
    "api_key",
    "apikey",
    "access_key",
    "secret_key",
];

/// Ends of names whose value often is a secret, but not always: `next_token=page2`.
const LIKELY_NAMES: [&str; 5] = ["token", "_pat", "_pass", "pwd", "passphrase"];

/// Headers whose value lets somebody in, and that no list above has.
const KEY_HEADERS: [&str; 3] = ["authorization", "proxy_authorization", "cookie"];

/// A shorter value after a likely name is an ordinary word too often.
const MIN_VALUE: usize = 8;

/// A longer text after a name is no value.
const MAX_VALUE: usize = 10_000;

/// Whether the file at `path` may hold a secret, by its name. In doubt it says yes: a file that is
/// missing on the map costs little.
pub fn is_secret(path: &str) -> bool {
    let path = path.to_lowercase();
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let mut name = name;
    while let Some(original) = COPIES.iter().find_map(|copy| name.strip_suffix(copy)) {
        name = original;
    }
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let is_data = DATA.contains(&ending);
    let mut folders = folders.split('/');
    // `src/secrets/mod.rs` is code, `secrets/db_password` is not.
    folders.any(|f| {
        FOLDERS.contains(&f)
            || f.starts_with(".env")
            || (is_data && STEMS.contains(&f))
            || (f == ".docker" && name == "config.json")
    }) || name.starts_with(".env")
        || NAMES.contains(&name)
        || KEYS.iter().any(|key| name.starts_with(key))
        || ENDINGS.contains(&ending)
        || (is_data && !ending.is_empty() && STEMS.iter().any(|s| says(stem, s)))
}

/// A text without the secrets that [`find`] tells. Programs print them when they fail.
pub fn mask(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut at = 0;
    for secret in find(text) {
        shown.push_str(&text[at..secret.start]);
        shown.push_str(HIDDEN);
        at = secret.end;
    }
    shown.push_str(&text[at..]);
    shown
}

/// Where the secrets stand that can be told by their form: passwords in addresses, private keys, keys of
/// well-known services, and values of names such as `DB_PASSWORD`. Others are not found: nothing tells
/// them from ordinary words.
pub fn find(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut in_key = false;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let (begin, end) = (start, start + line.trim_end_matches(['\n', '\r']).len());
        start += line.len();
        if in_key {
            // The lines of a key are one long word each. Anything else is not part of it.
            let ends = line.contains("-----END");
            in_key = !ends && !line.trim().contains(char::is_whitespace);
            if ends || in_key {
                if let Some(key) = found.last_mut() {
                    key.end = end;
                }
                continue;
            }
        }
        if let Some(at) = line
            .find("-----BEGIN")
            .filter(|_| line.contains("PRIVATE KEY"))
        {
            found.push(begin + at..end);
            in_key = !line.contains("-----END");
            continue;
        }
        let mut at = begin;
        // Whether the word before was a name whose value comes now: `password:` or `--token`.
        let (mut is_named, mut was_name) = (false, false);
        for word in line.split_inclusive(char::is_whitespace) {
            let mut secrets = Vec::new();
            in_addresses(word, &mut secrets);
            tokens(word, &mut secrets);
            in_assignments(word, &mut secrets);
            secrets.extend(after_name(word).filter(|_| is_named));
            // `password = value`: the name was the word before the sign.
            let is_sign = word.trim() == "=" && was_name;
            was_name = says_likely(word.trim());
            // `Authorization: Bearer` has its value after the name of the method.
            let is_method =
                ["bearer", "basic", "token"].contains(&word.trim().to_lowercase().as_str());
            is_named = names_next(word) || is_sign || (is_named && is_method);
            add_all(&mut found, secrets, at);
            at += word.len();
        }
    }
    found
}

/// Adds what stands in the word at `at`, in order. The same secret can be found in more than one way.
fn add_all(found: &mut Vec<Range<usize>>, mut secrets: Vec<Range<usize>>, at: usize) {
    secrets.sort_by_key(|s| s.start);
    for secret in secrets {
        let (start, end) = (at + secret.start, at + secret.end);
        match found.last_mut().filter(|last| start <= last.end) {
            Some(last) => last.end = last.end.max(end),
            None => found.push(start..end),
        }
    }
}

/// Whether a value is a secret when it has this name, such as `DB_PASSWORD`.
pub fn is_secret_name(name: &str) -> bool {
    let name = name.to_lowercase().replace('-', "_");
    SECRET_NAMES.iter().any(|end| name.ends_with(end))
}

/// Whether a value may be a secret when it has this name, such as `JIRA_TOKEN` or `DB_PASS`.
pub fn is_likely_name(name: &str) -> bool {
    let name = format!("_{}", name.to_lowercase().replace('-', "_"));
    is_secret_name(&name)
        || LIKELY_NAMES.iter().any(|end| name.ends_with(end))
        || KEY_HEADERS.contains(&&name[1..])
}

/// Signs around a name or a value: quotes, also in a quoted text, and what makes Markdown bold.
const AROUND: [char; 5] = ['"', '\'', '`', '*', '\\'];

/// Whether this word is a name, and its value is the next word.
fn names_next(word: &str) -> bool {
    let word = word.trim().trim_end_matches(AROUND);
    let name = word.strip_suffix([':', '=']);
    let name = name.or_else(|| word.trim_start_matches(AROUND).strip_prefix("--"));
    name.is_some_and(says_likely)
}

/// Whether a word is the name of a secret, without what stands around it: `{"password"`.
fn says_likely(word: &str) -> bool {
    let word = word.trim_end_matches(AROUND);
    let start = word.rfind(|c: char| !is_name(c));
    let name = start.map_or(word, |at| word[at..].trim_start_matches(|c| !is_name(c)));
    is_likely_name(name.trim_start_matches('-'))
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

/// The value in the word after a name. Somebody can also write about a password: `password: string`.
fn after_name(word: &str) -> Option<Range<usize>> {
    let value = word.trim_end();
    let begin = value.len() - value.trim_start_matches(AROUND).len();
    let value = &value[begin..];
    let value = value[..end_of_value(value)].trim_end_matches([',', ';']);
    looks_random(value).then_some(begin..begin + value.len())
}

/// Where a value ends that can stand in quotes, also in quotes inside of quotes: `\"`.
fn end_of_value(value: &str) -> usize {
    let end = value.find(['"', '\'', '`']).unwrap_or(value.len());
    value[..end].trim_end_matches('\\').len()
}

/// Whether a value can be a key: long, with a digit or the end of base64, and without a sign that only code has.
fn looks_random(value: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "+/=_.-!@#%^*~:".contains(c);
    value.len() >= MIN_VALUE
        && value.chars().all(fits)
        && (value.contains(|c: char| c.is_ascii_digit()) || value.ends_with('='))
}

/// The passwords in `postgres://app:password@db`.
fn in_addresses(word: &str, found: &mut Vec<Range<usize>>) {
    for (at, sign) in word.match_indices("://") {
        let begin = at + sign.len();
        let host = word[begin..].find(['/', '?', '#']);
        let end = host.map_or(word.len(), |at| begin + at);
        let Some(at) = word[begin..end].rfind('@').map(|at| begin + at) else {
            continue;
        };
        let colon = word[begin..at].find(':').map(|colon| begin + colon);
        found.extend(colon.filter(|colon| colon + 1 < at).map(|c| c + 1..at));
    }
}

/// The keys of well-known services.
fn tokens(word: &str, found: &mut Vec<Range<usize>>) {
    for start in TOKENS {
        // What was looked at once is not looked at again: a word can be very long.
        let mut from = 0;
        while let Some(at) = word[from..].find(start).map(|at| from + at) {
            from = at + start.len();
            let before = word[..at].chars().next_back();
            if before.is_some_and(char::is_alphanumeric) {
                continue;
            }
            let part = |c: char| is_name(c) || c == '.';
            let long = word[at..].find(|c| !part(c)).unwrap_or(word.len() - at);
            from = from.max(at + long);
            let key = word[at..at + long].trim_end_matches('.');
            // `sk-loading-spinner` is the name of a style.
            if key.len() >= MIN_TOKEN && key.contains(|c: char| c.is_ascii_digit()) {
                found.push(at..at + key.len());
            }
        }
    }
}

/// The value in `DB_PASSWORD=value`, and any of those in `https://host/x?page=2&token=value` or `{"password":"value"}`.
fn in_assignments(word: &str, found: &mut Vec<Range<usize>>) {
    let word = word.trim_end();
    let (mut from, mut is_first) = (0, true);
    while let Some(at) = word[from..].find(['=', ':']).map(|at| from + at) {
        // Up to the last name, so that nothing is read twice.
        let name = &word[from..at];
        from = at + 1;
        let is_assigned = word[at..].starts_with('=');
        // The first `=` can be followed by any value, but `==` compares.
        let is_only = is_assigned && std::mem::take(&mut is_first);
        if !says_likely(name) {
            continue;
        }
        let value = &word[from..];
        let quotes = value.len() - value.trim_start_matches(AROUND).len();
        let any = &value[quotes..];
        let any = &any[..end_of_value(any)];
        let name = name.trim_end_matches(AROUND);
        if is_only && is_secret_name(name) && !any.is_empty() && !any.starts_with('=') {
            found.push(from + quotes..from + quotes + any.len());
            return;
        }
        let part = value.split(['&', '#']).next().unwrap_or_default();
        if let Some(value) = after_name(part) {
            found.push(from + value.start..from + value.end);
            from += value.end;
        } else if value.len() > MAX_VALUE {
            // No secret is that long, and each of its names would look at all of it again.
            from += value.len().min(part.len());
        }
    }
}

/// Whether `word` is a whole part of a name: `prod.secrets` and `db-secrets`, but not `secretary`.
fn says(stem: &str, word: &str) -> bool {
    stem == word
        || stem.strip_suffix(word).is_some_and(ends_a_part)
        || stem.strip_prefix(word).is_some_and(begins_a_part)
}

fn ends_a_part(before: &str) -> bool {
    before.ends_with(['.', '-', '_'])
}

fn begins_a_part(after: &str) -> bool {
    after.starts_with(['.', '-', '_'])
}

#[cfg(test)]
mod tests {
    use super::{is_secret, mask};

    #[test]
    fn files_that_hold_secrets_are_known_by_their_names() {
        for path in [
            ".env",
            ".env.local",
            "api/.ENV.production",
            ".env.example",
            ".envrc",
            "prod.env",
            "certs/server.pem",
            "certs/Server.KEY",
            "android/release.jks",
            "deploy/id_ed25519",
            ".ssh/config",
            ".npmrc",
            "config/secrets.yaml",
            "config/prod.secrets.json",
            "db-credentials.toml",
            "service-account.json",
            "service-account-prod.json",
            "infra/prod.tfvars",
            ".env_production",
            ".env1",
            ".env~",
            ".envs/.production/.postgres",
            "server.key.bak",
            "server.pem.old",
            "id_rsa.bak",
            "id_rsa_deploy",
            "id_ed25519_sk",
            "ca.p7b",
            "key.asc",
            "private_key.json",
            "credentials.csv",
            "secrets/db.txt",
            "secrets/db_password",
            ".docker/config.json",
            "kubeconfig",
            "terraform.tfstate.backup",
            "prod.auto.tfvars.json",
            "client_secret_123.json",
        ] {
            assert!(is_secret(path), "{path}");
        }
    }

    #[test]
    fn code_about_secrets_is_an_ordinary_file() {
        for path in [
            "src/environment.rs",
            "src/secrets.rs",
            "src/keys.ts",
            "src/api_key.py",
            "docs/secretary.txt",
            "envelope/a.json",
            "src/env.d.ts",
            "src/secrets/mod.rs",
            "docs/old.md",
            "docker/config.json",
        ] {
            assert!(!is_secret(path), "{path}");
        }
    }

    #[test]
    fn secrets_in_a_text_are_hidden_and_the_rest_stays() {
        for (text, hidden) in [
            (
                "cannot reach postgres://app:hunter2@db/x now",
                "cannot reach postgres://app:[hidden]@db/x now",
            ),
            ("DB_PASSWORD=hunter2 set", "DB_PASSWORD=[hidden] set"),
            ("key 'sk-live-4f9dA81bc7720e'.", "key '[hidden]'."),
            (
                "a\n-----BEGIN PRIVATE KEY-----\nMIIhunter2\n-----END PRIVATE KEY-----\nb",
                "a\n[hidden]\nb",
            ),
        ] {
            assert_eq!(mask(text), hidden);
        }
        let key = "9f86d081884c7d659a2f";
        for around in [
            ("Authorization: Bearer ", ""),
            ("authorization: Basic ", "\nnext"),
            ("X-Api-Key: ", ""),
            ("Private-Token: ", ""),
            ("  \"password\": \"", "\","),
            ("run --api-key ", " --port 80801234"),
            ("run --token=", ""),
            ("https://a.test/x?page=2&token=", "&b=1"),
            ("JIRA_TOKEN=", " make"),
            ("{\"user\":\"mina\",\"password\":\"", "\"}"),
            ("password: `", "`"),
            ("**Password:** ", ""),
            ("password = ", ""),
            ("DB_PASSWORD=\"", "\""),
            ("{\\\"api_key\\\": \\\"", "\\\"}"),
        ] {
            let (before, after) = around;
            assert_eq!(
                mask(&format!("{before}{key}{after}")),
                format!("{before}[hidden]{after}")
            );
        }
        for text in [
            "password: string, token: required and Cookie: none",
            "password: string(255) or next_token=page2",
            "expected token: Identifier\n\tat a.ts:1  é",
            "assert password == other",
            "the password = what you typed, see tokens: page2",
            "{\"password\":\"string\",\"max_tokens\":100000000}",
            "see https://acme.example/a@b?c=d and sk-loading-spinner-wrapper",
            "git@acme.example:a/b.git",
        ] {
            assert_eq!(mask(text), text);
        }
    }

    #[test]
    fn every_secret_of_a_word_is_hidden_and_a_long_word_is_read_quickly() {
        let key = "sk-live-4f9dA81bc7720e";
        let line = format!("mina,{key},ghp_{}", "a1".repeat(12));
        assert_eq!(mask(&line), "mina,[hidden],[hidden]");
        let two = format!("https://a:b1@x/,https://c:d2@y/?token={key}&secret={key}");
        assert_eq!(
            mask(&two),
            "https://a:[hidden]@x/,https://c:[hidden]@y/?token=[hidden]&secret=[hidden]"
        );
        let begin = std::time::Instant::now();
        for part in ["a=", "token=", "token=(", "sk-", "a://", "password:"] {
            let _ = super::find(&part.repeat(400_000 / part.len()));
        }
        assert!(begin.elapsed().as_secs() < 10, "{:?}", begin.elapsed());
    }
}
