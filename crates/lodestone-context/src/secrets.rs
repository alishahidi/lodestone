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
        let mut is_named = false;
        for word in line.split_inclusive(char::is_whitespace) {
            let secret = in_address(word)
                .or_else(|| token(word))
                .or_else(|| in_assignment(word))
                .or_else(|| after_name(word).filter(|_| is_named));
            // `Authorization: Bearer` has its value after the name of the method.
            let is_method =
                ["bearer", "basic", "token"].contains(&word.trim().to_lowercase().as_str());
            is_named = names_next(word) || (is_named && is_method);
            found.extend(secret.map(|s| at + s.start..at + s.end));
            at += word.len();
        }
    }
    found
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

/// Whether this word is a name, and its value is the next word.
fn names_next(word: &str) -> bool {
    let word = word.trim();
    let name = word.strip_suffix(':').or_else(|| word.strip_prefix("--"));
    name.is_some_and(|name| is_likely_name(name.trim_matches(['"', '\'', '-'])))
}

/// The value in the word after a name. Somebody can also write about a password: `password: string`.
fn after_name(word: &str) -> Option<Range<usize>> {
    let value = word.trim_end();
    let begin = value.len() - value.trim_start_matches(['"', '\'']).len();
    let value = value[begin..].trim_end_matches(['"', '\'', ',', ';']);
    looks_random(value).then_some(begin..begin + value.len())
}

/// Whether a value can be a key: long, with a digit or the end of base64, and without a sign that only code has.
fn looks_random(value: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || "+/=_.-!@#%^*~:".contains(c);
    value.len() >= MIN_VALUE
        && value.chars().all(fits)
        && (value.contains(|c: char| c.is_ascii_digit()) || value.ends_with('='))
}

/// The password in `postgres://app:password@db`.
fn in_address(word: &str) -> Option<Range<usize>> {
    let begin = word.find("://")? + 3;
    let host = word[begin..].find(['/', '?', '#']);
    let end = host.map_or(word.len(), |at| begin + at);
    let at = begin + word[begin..end].rfind('@')?;
    let colon = begin + word[begin..at].find(':')?;
    (colon + 1 < at).then_some(colon + 1..at)
}

fn token(word: &str) -> Option<Range<usize>> {
    TOKENS.iter().find_map(|start| {
        let at = word.find(start)?;
        let before = word[..at].chars().next_back();
        if before.is_some_and(char::is_alphanumeric) {
            return None;
        }
        let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        let long = word[at..].find(|c| !part(c)).unwrap_or(word.len() - at);
        let key = word[at..at + long].trim_end_matches('.');
        // `sk-loading-spinner` is the name of a style.
        let is_key = key.len() >= MIN_TOKEN && key.contains(|c: char| c.is_ascii_digit());
        is_key.then_some(at..at + key.len())
    })
}

/// The value in `DB_PASSWORD=value`.
fn in_assignment(word: &str) -> Option<Range<usize>> {
    let (name, value) = word.trim_end().split_once('=')?;
    let is_secret = is_secret_name(name);
    let begin = name.len() + 1;
    // `==` compares.
    let is_value = !value.is_empty() && !value.starts_with('=');
    if is_secret && is_value {
        return Some(begin..begin + value.len());
    }
    // Any of the pairs in `https://host/x?page=2&token=value`, and `--token=value`.
    word.match_indices('=').find_map(|(at, _)| {
        let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        let name = word[..at].rsplit(|c| !part(c)).next().unwrap_or_default();
        let value = word[at + 1..].split(['&', '#']).next().unwrap_or_default();
        let value = after_name(value).filter(|_| is_likely_name(name))?;
        Some(at + 1 + value.start..at + 1 + value.end)
    })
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
            "see https://acme.example/a@b?c=d and sk-loading-spinner-wrapper",
            "git@acme.example:a/b.git",
        ] {
            assert_eq!(mask(text), text);
        }
    }
}
