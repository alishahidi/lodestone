//! Files that never reach a prompt, not even by name: they hold passwords, keys or certificates.

/// Endings of keys, certificates and stores of them.
const ENDINGS: [&str; 17] = [
    "pem", "key", "p8", "p12", "pfx", "jks", "keystore", "crt", "cer", "der", "csr", "ppk", "kdbx",
    "gpg", "pgp", "env", "tfvars",
];

/// Whole names of files that programs keep passwords and keys in.
const NAMES: [&str; 14] = [
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    ".envrc",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".htpasswd",
    ".pgpass",
    ".git-credentials",
    "credentials",
    "terraform.tfstate",
];

/// Names of data files, without their ending, that say they hold secrets.
const STEMS: [&str; 6] = [
    "secret",
    "secrets",
    "credential",
    "credentials",
    "service-account",
    "service_account",
];

/// Endings of data files. `secrets.rs` is code about secrets, `secrets.yaml` holds them.
const DATA: [&str; 9] = [
    "json",
    "yaml",
    "yml",
    "toml",
    "ini",
    "txt",
    "xml",
    "properties",
    "conf",
];

/// Folders with nothing else in them.
const FOLDERS: [&str; 4] = [".ssh", ".aws", ".gnupg", ".kube"];

/// Whether the file at `path` may hold a secret, by its name. In doubt it says yes: a file that is
/// missing on the map costs little.
pub fn is_secret(path: &str) -> bool {
    let path = path.to_lowercase();
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let env = |part: &str| part == ".env" || part.starts_with(".env.") || part.starts_with(".env-");
    folders
        .split('/')
        .any(|folder| FOLDERS.contains(&folder) || env(folder))
        || env(name)
        || NAMES.contains(&name)
        || ENDINGS.contains(&ending)
        || (DATA.contains(&ending) && STEMS.iter().any(|s| says(stem, s)))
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
    use super::is_secret;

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
        ] {
            assert!(!is_secret(path), "{path}");
        }
    }
}
