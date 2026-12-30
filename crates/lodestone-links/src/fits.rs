//! Whether another project has what a change needs from it: settings that are new, and routes that a gateway has to know.
//! It knows the usual ways of many languages and tools, and says nothing where it knows none. Only names, files and lines
//! leave this module. A value is never kept, because it can be a secret.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use lodestone_domain::walk::{Fit, FitState};
use regex::Regex;

use crate::comments::without_comments;
use crate::flat;
use crate::lines::Lines;
use crate::service::{self, is_named_after, PROFILES};
use crate::source::{is_client, pattern};
use crate::walk::{ending, is_read, SOURCE};

/// Keys below keys that are followed in a file with settings. More than six are rare.
const MAX_KEYS: usize = 12;
/// Most results of one sort. More are no help to anybody.
const MAX_FITS: usize = 60;

/// One file of a project, as a commit has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileText {
    /// Its path in the project.
    pub path: String,
    /// What it says.
    pub text: String,
}

/// What is compared.
#[derive(Debug, Clone, Copy)]
pub struct Sides<'a> {
    /// The name of the project with the change. Files of the other project are often named after it.
    pub project: &'a str,
    /// The files of the change as they were.
    pub before: &'a [FileText],
    /// The same files as they will be.
    pub after: &'a [FileText],
    /// Every file with settings of the project, as it will be.
    pub own: &'a [FileText],
    /// Every file with settings of the other project.
    pub other: &'a [FileText],
    /// The branch that comes in. Its name says for which place it is, such as `staging`.
    pub branch: &'a str,
}

/// `${NAME}` and `${NAME:the usual}`. Compose writes `${NAME:-the usual}` and `${NAME-the usual}`, and `${NAME:?why}` when it must be there.
static HOLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{([A-Za-z][\w.\-]*)([:?][^}]*)?\}"));
/// `process.env.NAME`.
static DOTTED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\b(?:process|import\.meta)\.env\.([A-Z][A-Z0-9_]*)\b"));
/// What stands behind a setting that the program cannot do without: `|| throw`, `or die`, and arguments that are no usual value.
static MUST: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^[)\]\s]*(?:(?:\|\||\?\?|\?:|or\b)\s*\(?\s*(?:raise|throw|die|abort|exit|panic|fail)",
        r"|,\s*(?:System\.)?EnvironmentVariableTarget)",
    ))
});
/// A usual value that says nothing: `|| ""`.
static EMPTY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"^[)\]\s]*(?:,|\|\||\?\?|\?:|or\b)\s*(?:""|''|``|null\b|nil\b|None\b|undefined\b)"#)
});
/// A usual value: `, "x"`, `|| "x"`, `?? "x"`, `?: "x"`, `or "x"`, `.unwrap_or("x")` and `.orElse("x")`.
static USUAL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^[)\]\s]*(?:,|\|\||\?\?|\?:|or\b|\.unwrap_or|\.or_else|\.orElse|\.map_or)")
});
/// The program asks whether it is there: `== "true"`, `.is_ok()`, and in Go `if url == ""` on the next line.
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"^[)\]\s]*(?:[=!]=|\.ok\(|\.is_ok|\.is_err|if\s+\w+\s*[=!]=\s*"")"#)
});
/// `NAME ? a : b` and `NAME?.trim()`. In Rust the same sign means that it must be there.
static CHOSEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[)\]\s]*\?"));
/// The block of Ruby that gives a usual value: `ENV.fetch("NAME") { "x" }`.
static BLOCK: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*\)\s*(?:\{|do\b)"));
static CONDITION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:if|unless|elif|while)\b"));
/// Names that the computer or the tool gives by itself.
const GIVEN_BY_ITSELF: [&str; 20] = [
    "NODE_ENV",
    "RAILS_ENV",
    "RACK_ENV",
    "CI",
    "HOME",
    "PATH",
    "PWD",
    "USER",
    "USERNAME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "SHELL",
    "LANG",
    "TERM",
    "TZ",
    "TMP",
    "TEMP",
    "TMPDIR",
    "HOSTNAME",
];
/// What Vite gives by itself in `import.meta.env`.
const GIVEN_BY_VITE: [&str; 5] = ["MODE", "DEV", "PROD", "SSR", "BASE_URL"];
/// `os.getenv("NAME")`, `os.environ["NAME"]`, `env::var("NAME")`, `ENV.fetch("NAME")` and the like.
static CALLED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?:\b(?:getenv|Getenv|LookupEnv|environ|environ\.get|env|env\.get|env::var|env::var_os|ENV|ENV\.fetch",
        r"|environment|get_env|GetEnvironmentVariable)|\benv!|\$_ENV)",
        r#"\s*[(\[]\s*["']([A-Z][A-Z0-9_]*)["']"#,
    ))
});
/// `NAME=value`, `NAME: value` and `- NAME=value`, as in files with an environment, Compose and Kubernetes.
static SET: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?m)^[ \t]*(?:-[ \t]+|export[ \t]+)?["']?([A-Z][A-Z0-9_]*)["']?[ \t]*[=:]([^\n]*)$"#)
});
/// `- name: NAME` of Kubernetes, with the value on the next line. Without one it comes from somewhere that is named there.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?m)^[ \t]*(?:-[ \t]+)?name:[ \t]*["']?([A-Z][A-Z0-9_]*)["']?[ \t]*\r?$(?:\n[ \t]*value:([^\n]*)$)?"#,
    )
});
/// A value that only names where the real one comes from: `${NAME}`, `$NAME`, `{{ name }}` and `<name>`.
static PASSED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:\$\{[A-Za-z][\w.\-]*(?::?\?[^}]*)?\}|\$[A-Za-z_]\w*|\{\{[^{}]*\}\}|<[^<>]*>)$")
});
/// A key of YAML with a list below it. [`flat`] does not keep the items of one.
static LISTED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?m)^[ \t]*(?:-[ \t]+)?["']?([\w.\-]+)["']?:[ \t]*\r?\n[ \t]*-[ \t]"#)
});
static VALUE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"@Value\s*\(\s*(?:value\s*=\s*)?"([^"]*)""#));
static GROUP: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"@ConfigurationProperties\s*\(\s*(?:(?:prefix|value)\s*=\s*)?"([\w.\-]+)""#)
});
static ABOVE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"@RequestMapping\s*\(\s*(?:(?:value|path)\s*=\s*)?\{?\s*"([^"]*)""#)
});
static SERVED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"@(?:Get|Post|Put|Delete|Patch)Mapping\s*\(\s*(?:(?:value|path)\s*=\s*)?\{?\s*"([^"]*)""#,
    )
});
/// `app.get("/rates")` of Express, `@app.post("/rates")` of FastAPI, `mux.HandleFunc("/rates")` of Go and the like.
static ROUTED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"\b(?:app|router|server|mux|api|bp|blueprint|r|e)",
        r"\.(?:(?i:get|post|put|delete|patch)|route|all|Handle|HandleFunc)",
        r#"\s*\(\s*["'`](/[^"'`]*)"#,
    ))
});
/// `Path=/rates/**,/fees/**` of Spring Cloud Gateway.
static GATE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\bPath=([^\s"'\]]+)"#));
/// `location /rates` of nginx, and ``PathPrefix(`/rates`)`` of Traefik. Both let through what is below too.
static BELOW: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"\blocation\s+(?:\^~\s+)?(/[^\s{]*)|\bPathPrefix\(\s*[`"'](/[^`"']*)"#)
});
/// `path: /rates` of an ingress of Kubernetes.
static INGRESS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?m)^\s*(?:-\s+)?path:\s*["']?(/[^\s"']*)"#));

/// Whether a file can say which settings or routes a project needs.
pub fn is_of_use(path: &str) -> bool {
    (is_read(path) && SOURCE.contains(&ending(path))) || is_settings(path)
}

/// Whether a file can hold settings: of a program, of a server, or of the place where it runs. An example sets nothing.
pub fn is_settings(path: &str) -> bool {
    let is_kind = matches!(
        ending(path),
        "yml" | "yaml" | "properties" | "toml" | "ini" | "conf" | "tfvars"
    );
    let name = path.rsplit('/').next().unwrap_or(path);
    let is_example = ["example", "sample", "template"]
        .iter()
        .any(|word| name.contains(word));
    !is_example && (is_environment(name) || (is_read(path) && is_kind))
}

/// `.env`, `.env.staging` and `staging.env`. Only names are taken out of it, never a value.
fn is_environment(name: &str) -> bool {
    name == ".env" || name.starts_with(".env.") || name.ends_with(".env")
}

/// The same name for every way to write it: `rate.api-url`, `RATE_API_URL` and `rateApiUrl` are one setting.
pub(crate) fn plain(name: &str) -> String {
    let kept = name.chars().filter(|c| c.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// Whether a file is about one of these projects: it, or a folder of it, has the name.
fn is_about(path: &str, names: &[String]) -> bool {
    let in_folder = |name: &str| path.split('/').rev().skip(1).any(|folder| folder == name);
    names
        .iter()
        .any(|n| is_named_after(path, n) || in_folder(n))
}

/// Names of files whose settings count for every service.
const FOR_ALL: [&str; 9] = [
    "application",
    "bootstrap",
    "common",
    "shared",
    "global",
    "base",
    "default",
    "defaults",
    "values",
];

fn is_for_all(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    is_environment(name) || FOR_ALL.iter().any(|known| is_named_after(path, known))
}

/// Folders that say for which place the files in them are.
const PLACES: [&str; 11] = [
    "dev",
    "development",
    "local",
    "qa",
    "stage",
    "staging",
    "prod",
    "production",
    "test",
    "uat",
    "preprod",
];

/// The place that a file is for, by the end of its name or by a folder. `None` when it counts everywhere.
fn profile(path: &str) -> Option<&str> {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut words: Vec<&str> = name.split(['-', '_', '.']).collect();
    if !name.starts_with(".env") && words.len() > 1 {
        words.pop();
    }
    let last = words.last().copied().filter(|w| *w != "default");
    let by_name = last.filter(|w| PROFILES.contains(w));
    by_name.or_else(|| folders.split('/').rev().find(|f| PLACES.contains(f)))
}

/// What the place of a branch can be called in the name of a file. Empty when the branch is not one of a place.
fn places_of(branch: &str) -> &'static [&'static str] {
    match branch.rsplit('/').next().unwrap_or(branch) {
        "staging" | "stage" => &["staging", "stage"],
        "main" | "master" | "production" | "prod" => &["prod", "production"],
        "develop" | "development" | "dev" => &["dev", "development"],
        "qa" => &["qa"],
        "test" => &["test"],
        "uat" => &["uat"],
        "preprod" => &["preprod"],
        _ => &[],
    }
}

/// What a file says about the value of a setting. The value itself is never kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Says {
    /// Its name stands there, with nothing behind it.
    Nothing,
    /// It is passed on, and the value comes from somewhere else.
    PassedOn,
    /// There is a value.
    Value,
}

fn says(value: &str) -> Says {
    let value = value.trim().trim_end_matches(',');
    let bare = value.trim_matches(['"', '\'']).trim();
    if bare.is_empty() || (bare == value && matches!(bare, "null" | "~")) {
        Says::Nothing
    } else if PASSED.is_match(bare) {
        Says::PassedOn
    } else {
        Says::Value
    }
}

/// The keys of a file with settings, each with what it says about the value.
fn keys(path: &str, text: &str) -> Vec<(String, Says)> {
    let is_yaml = matches!(ending(path), "yml" | "yaml");
    let entries = match is_yaml {
        true => flat::yaml_to(text, MAX_KEYS),
        false => service::properties(text),
    };
    let lists: BTreeSet<&str> = match is_yaml {
        true => LISTED
            .captures_iter(text)
            .filter_map(|c| c.get(1).map(|key| key.as_str()))
            .collect(),
        false => BTreeSet::new(),
    };
    // A key with something below it has no value of its own, and is not empty all the same.
    let has_more = |at: usize| {
        let next = entries.get(at + 1);
        is_yaml && next.is_some_and(|(keys, _)| keys.len() > entries[at].0.len())
    };
    let all = entries.iter().enumerate();
    all.map(|(at, (keys, value))| {
        let is_list = keys.last().is_some_and(|key| lists.contains(key.as_str()));
        let says = if has_more(at) || is_list {
            Says::Value
        } else {
            says(value)
        };
        (keys.join("."), says)
    })
    .collect()
}

/// The names that a file sets for the environment of a program, as they are written.
fn set_in(text: &str) -> Vec<(&str, Says)> {
    let all = SET.captures_iter(text).filter_map(|c| {
        let (name, value) = (c.get(1)?, c.get(2)?);
        let more = &text[value.end()..];
        let is_block = value.as_str().trim().is_empty() && is_deeper(c.get(0)?.as_str(), more);
        let says = if is_block {
            Says::Value
        } else {
            says(value.as_str())
        };
        Some((name.as_str(), says))
    });
    let named = NAMED.captures_iter(text).filter_map(|c| {
        let says = c.get(2).map_or(Says::Value, |value| says(value.as_str()));
        Some((c.get(1)?.as_str(), says))
    });
    all.chain(named).collect()
}

/// Whether the next line is moved in more than this one, so that it belongs to it.
fn is_deeper(line: &str, more: &str) -> bool {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut next = more.lines().filter(|l| !l.trim().is_empty());
    line.trim_end().ends_with(':') && next.next().is_some_and(|l| indent(l) > indent(line))
}

/// Something that a project needs from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    name: String,
    /// It names a whole group of settings.
    is_group: bool,
    /// The code asks whether it is there, so it may do without.
    is_unsure: bool,
    place: String,
}

/// Whether the code at one place needs a setting. `None` when it has a usual value there.
fn is_needed(path: &str, before: &str, after: &str) -> Option<bool> {
    let line = before.rsplit('\n').next().unwrap_or(before);
    let is_js = matches!(
        ending(path),
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte"
    );
    // In C# and PHP a second argument is no usual value here.
    let is_php =
        ending(path) == "php" && line.contains("getenv") && after.trim_start().starts_with(',');
    if MUST.is_match(after) {
        return Some(true);
    }
    if is_php {
        return Some(!USUAL.is_match(after.trim_start().trim_start_matches(|c| c != ')')));
    }
    if EMPTY.is_match(after) {
        return Some(false);
    }
    if USUAL.is_match(after) || (ending(path) == "rb" && BLOCK.is_match(after)) {
        return None;
    }
    let is_asked = ASKED.is_match(after)
        || (is_js && CHOSEN.is_match(after))
        || line.contains("LookupEnv")
        || CONDITION.is_match(line);
    Some(!is_asked)
}

/// The names between `${` and `}`, each with whether it is needed for sure. One with a usual value works without anybody.
fn holes(text: &str) -> Vec<(&str, bool)> {
    let found = HOLE.captures_iter(text).filter_map(|c| {
        let name = c.get(1)?.as_str();
        // `${NAME-the usual}`: a name of the environment has no such sign.
        let is_short = name.split_once('-').is_some_and(|(first, _)| {
            first
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        });
        match c.get(2).map_or("", |usual| usual.as_str()) {
            _ if is_short => None,
            "" => Some((name, true)),
            must if must.starts_with('?') || must.starts_with(":?") => Some((name, true)),
            ":" | ":-" => Some((name, false)),
            _ => None,
        }
    });
    found.collect()
}

/// What some files need, by the plain name.
fn wanted(files: &[FileText]) -> BTreeMap<String, Wanted> {
    let mut all = BTreeMap::new();
    for FileText { path, text } in files {
        let text = &without_comments(path, text);
        // Each name, whether it is a group, and whether it is needed for sure.
        let mut names: Vec<(&str, bool, bool)> = vec![];
        if is_settings(path) {
            names.extend(
                holes(text)
                    .into_iter()
                    .map(|(name, sure)| (name, false, sure)),
            );
        } else {
            for sign in [&DOTTED, &CALLED] {
                names.extend(sign.captures_iter(text).filter_map(|c| {
                    let (all, name) = (c.get(0)?, c.get(1)?.as_str());
                    let is_vite =
                        all.as_str().starts_with("import") && GIVEN_BY_VITE.contains(&name);
                    // The word before a call says something too, such as `LookupEnv`.
                    let (before, after) = (&text[..all.end()], &text[all.end()..]);
                    let sure = is_needed(path, before, after)?;
                    (!is_vite).then_some((name, false, sure))
                }));
            }
        }
        if matches!(ending(path), "java" | "kt") {
            let values = VALUE.captures_iter(text).filter_map(|c| c.get(1));
            let inside = values.flat_map(|value| holes(value.as_str()));
            names.extend(inside.map(|(name, sure)| (name, false, sure)));
            let groups = GROUP.captures_iter(text).filter_map(|c| c.get(1));
            names.extend(groups.map(|group| (group.as_str(), true, true)));
        }
        let mut lines = Lines::new(path, text);
        for (name, is_group, is_sure) in names {
            if GIVEN_BY_ITSELF.contains(&name) {
                continue;
            }
            let place = lines.place(name);
            let new = Wanted {
                name: name.to_owned(),
                is_group,
                is_unsure: !is_sure,
                place,
            };
            // One place that needs it for sure counts more than others that ask for it.
            match all.entry(plain(name)) {
                Entry::Vacant(free) => {
                    free.insert(new);
                }
                Entry::Occupied(mut kept) => {
                    let kept: &mut Wanted = kept.get_mut();
                    if kept.is_unsure && is_sure {
                        *kept = new;
                    }
                }
            }
        }
    }
    all
}

/// Whether a file names settings or keeps them.
pub(crate) fn says_settings(path: &str, text: &str) -> bool {
    let signs = [&DOTTED, &CALLED, &VALUE, &GROUP, &SERVED, &ROUTED];
    is_settings(path) || (is_of_use(path) && signs.iter().any(|sign| sign.is_match(text)))
}

/// The routes that some files serve, each with its place.
fn served(files: &[FileText]) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for FileText { path, text } in files.iter().filter(|f| !is_settings(&f.path)) {
        for (route, place) in routes_in(path, &without_comments(path, text)) {
            all.entry(route).or_insert(place);
        }
    }
    all
}

/// The routes that a file without its comments serves, each with its place.
pub(crate) fn routes_in(path: &str, text: &str) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    // A Java interface that calls another project has the same words as a server.
    if is_client(text) {
        return all;
    }
    let mut lines = Lines::new(path, text);
    let above = ABOVE.captures(text).map(|c| c[1].to_owned());
    for route in SERVED.captures_iter(text) {
        let parts = [above.as_deref().unwrap_or_default(), &route[1]];
        let parts = parts.iter().flat_map(|p| p.split('/'));
        let parts: Vec<_> = parts.filter(|p| !p.is_empty()).collect();
        let place = lines.place(&route[1]);
        all.entry(format!("/{}", parts.join("/"))).or_insert(place);
    }
    for route in ROUTED.captures_iter(text) {
        let place = lines.place(&route[1]);
        all.entry(route[1].to_owned()).or_insert(place);
    }
    all
}

/// The routes that a file of a gateway knows. What lets everything below through ends with `/**`.
fn gates_in(text: &str) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for found in GATE.captures_iter(text) {
        all.extend(found[1].split(',').map(str::to_owned));
    }
    let below = |path: &str| format!("{}/**", path.trim_end_matches('/'));
    for found in BELOW.captures_iter(text) {
        let path = found.get(1).or(found.get(2));
        all.extend(path.map(|p| below(p.as_str())));
    }
    if text.contains("kind: Ingress") {
        all.extend(INGRESS.captures_iter(text).map(|c| below(&c[1])));
    }
    // One that lets everything through says nothing about a route.
    all.retain(|gate| gate != "/**");
    all
}

/// Whether a gateway lets a route through. It can take a part away from the front, so the end of its path counts too.
fn lets_through(gate: &str, route: &str) -> bool {
    let is_open = gate.contains('*') || gate.contains('{');
    let fixed = gate.split(['*', '{']).next().unwrap_or(gate);
    let fixed = fixed.trim_end_matches('/');
    let first = route.split('/').nth(1).unwrap_or_default();
    let ends_like = fixed.rsplit('/').next() == Some(first);
    let is_below = route == fixed || (is_open && route.starts_with(&format!("{fixed}/")));
    is_below || (is_open && ends_like)
}

/// The names that these files want, as [`plain`] writes them.
pub(crate) fn names_wanted(files: &[FileText]) -> BTreeSet<String> {
    wanted(files).into_keys().collect()
}

/// Compares what a change needs with what another project has. `None` when the other project keeps nothing for this one.
pub fn compare(id: &str, name: &str, sides: &Sides<'_>) -> Option<Vec<Fit>> {
    let mut services = vec![sides.project.to_owned()];
    for FileText { path, text } in sides.own {
        services.extend(service::read(path, &without_comments(path, text)).own);
    }
    let before = wanted(sides.before);
    let after = wanted(sides.after);
    // A file that sets what this project reads is about it too, whatever its name is.
    let mut used: BTreeSet<String> = wanted(sides.own).into_keys().collect();
    used.extend(before.keys().chain(after.keys()).cloned());
    let is_own = |f: &FileText| {
        let sets = || {
            set_in(&f.text)
                .iter()
                .any(|(n, _)| used.contains(&plain(n)))
        };
        is_about(&f.path, &services) || sets()
    };
    let keeps_settings = sides.other.iter().any(is_own);
    let gates: Vec<String> = sides.other.iter().flat_map(|f| gates_in(&f.text)).collect();
    if !keeps_settings && gates.is_empty() {
        return None;
    }
    let new =
        |what: &str, state: FitState, place: &str, there: Option<String>, words: String| Fit {
            project_id: id.to_owned(),
            project: name.to_owned(),
            name: what.to_owned(),
            state,
            place: place.to_owned(),
            there,
            words,
        };
    let mut fits = vec![];
    if keeps_settings {
        let files = sides
            .other
            .iter()
            .filter(|f| is_own(f) || is_for_all(&f.path));
        let given: Vec<Given> = files.flat_map(given_in).collect();
        let known: Vec<String> = sides
            .own
            .iter()
            .flat_map(|f| keys(&f.path, &without_comments(&f.path, &f.text)))
            .filter(|(_, says)| *says == Says::Value)
            .map(|(key, _)| plain(&key))
            .collect();
        for (key, want) in &after {
            let is_known = known
                .iter()
                .any(|k| k == key || (want.is_group && k.starts_with(key.as_str())));
            if before.contains_key(key) || is_known {
                continue;
            }
            let (state, there, words) = judge(name, key, want, &given, sides.branch);
            fits.push(new(&want.name, state, &want.place, there, words));
        }
    }
    fits.truncate(MAX_FITS);
    if !gates.is_empty() {
        let before = served(sides.before);
        let routes = served(sides.after).into_iter();
        let routes = routes.filter(|(route, _)| !before.contains_key(route));
        for (route, place) in routes.take(MAX_FITS) {
            // What a gateway changes on the way cannot be read out of its file for sure, so this is never "missing".
            let (state, words) = match gates.iter().any(|g| lets_through(g, &route)) {
                true => (FitState::Has, format!("{name} has a route for {route}.")),
                false => (
                    FitState::Unclear,
                    format!("No route for {route} was found in {name}. Look at its gateway."),
                ),
            };
            fits.push(new(&route, state, &place, None, words));
        }
    }
    // What is missing first.
    fits.sort_by_key(|f| match f.state {
        FitState::Missing => 0,
        FitState::Unclear => 1,
        FitState::Has => 2,
    });
    Some(fits)
}

/// A setting that the other project has.
struct Given {
    plain: String,
    profile: Option<String>,
    says: Says,
    place: String,
}

fn given_in(FileText { path, text }: &FileText) -> Vec<Given> {
    let text = &without_comments(path, text);
    let mut lines = Lines::new(path, text);
    let mut add = |name: &str, shown: &str, says: Says| Given {
        plain: plain(name),
        profile: profile(path).map(str::to_owned),
        says,
        place: lines.place(shown),
    };
    let mut all = vec![];
    for (key, says) in keys(path, text) {
        let shown = match ending(path) {
            "yml" | "yaml" => key.rsplit('.').next().unwrap_or(&key),
            _ => key.as_str(),
        };
        all.push(add(&key, shown, says));
    }
    for (name, says) in set_in(text) {
        all.push(add(name, name, says));
    }
    all
}

fn judge(
    project: &str,
    plain: &str,
    want: &Wanted,
    given: &[Given],
    branch: &str,
) -> (FitState, Option<String>, String) {
    let name = &want.name;
    let is_it = |g: &&Given| g.plain == plain || (want.is_group && g.plain.starts_with(plain));
    let found: Vec<&Given> = given.iter().filter(is_it).collect();
    let places = places_of(branch);
    let is_here = |g: &&&Given| {
        let profile = g.profile.as_deref();
        // Without a branch every place counts.
        branch.is_empty() || profile.is_none_or(|p| places.contains(&p))
    };
    // What is said for this place counts more than what is said for all, also when it says less.
    let here: Vec<_> = found.iter().filter(is_here).collect();
    let own = here.iter().filter(|g| g.profile.is_some());
    let best = own.max_by_key(|g| g.says);
    if let Some(here) = best.or_else(|| here.iter().max_by_key(|g| g.says)) {
        let (state, words) = match here.says {
            Says::Value => (FitState::Has, format!("{project} has {name}.")),
            Says::PassedOn => (
                FitState::Unclear,
                format!("{project} passes {name} on. Where its value comes from cannot be seen."),
            ),
            Says::Nothing => (
                FitState::Unclear,
                format!("{project} names {name}, but without a value."),
            ),
        };
        return (state, Some(here.place.clone()), words);
    }
    let mut elsewhere: Vec<&str> = found.iter().filter_map(|g| g.profile.as_deref()).collect();
    elsewhere.sort_unstable();
    elsewhere.dedup();
    let there = found.first().map(|g| g.place.clone());
    match (elsewhere.is_empty(), places.first()) {
        (false, Some(place)) => {
            let others = elsewhere.join(", ");
            let words = format!("{project} has {name} for {others}, but not for {place}.");
            (FitState::Missing, there, words)
        }
        (false, None) => {
            let words = format!("{project} has {name} only for {}.", elsewhere.join(", "));
            (FitState::Unclear, there, words)
        }
        (true, _) if want.is_group => {
            let words = format!("Nothing of {name} was found in {project}.");
            (FitState::Unclear, None, words)
        }
        (true, _) if want.is_unsure => {
            let words = format!(
                "{name} is new, and {project} does not have it. The code may do without it."
            );
            (FitState::Unclear, None, words)
        }
        (true, _) => {
            let words = format!("{name} is new, and {project} does not have it.");
            (FitState::Missing, None, words)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> FileText {
        FileText {
            path: path.into(),
            text: text.into(),
        }
    }

    const APP: &str = "src/main/resources/application.yml";

    fn app(rest: &str) -> FileText {
        let text = format!("spring:\n  application:\n    name: billing-api\n{rest}");
        file(APP, &text)
    }

    /// What is said about a setting that is new, with these files in the config project.
    fn said(other: &[FileText], branch: &str) -> Vec<(FitState, String)> {
        let before = [app("")];
        let after = [app("rate:\n  api-url: ${RATE_API_URL}\n")];
        let sides = Sides {
            project: "billing-api",
            before: &before,
            after: &after,
            own: &after,
            other,
            branch,
        };
        let fits = compare("p2", "billing-config", &sides).unwrap_or_default();
        fits.into_iter().map(|f| (f.state, f.words)).collect()
    }

    #[test]
    fn a_new_setting_is_looked_up_for_the_place_of_the_branch() {
        let base = file("billing-api.yml", "server:\n  port: 8080\n");
        let has = "rate:\n  api-url: https://rates.example\n";
        let dev = file("billing-api-dev.yml", has);
        let missing = |words: &str| vec![(FitState::Missing, words.to_owned())];
        let nowhere = missing("RATE_API_URL is new, and billing-config does not have it.");
        assert_eq!(said(std::slice::from_ref(&base), "staging"), nowhere);
        let only_dev = missing("billing-config has RATE_API_URL for dev, but not for staging.");
        assert_eq!(said(&[base.clone(), dev.clone()], "staging"), only_dev);
        let state = |files: &[FileText], branch: &str| said(files, branch)[0].0;
        assert_eq!(state(&[base.clone(), dev], "feat/rates"), FitState::Unclear);
        // For everybody, for this place, and written in another way.
        for (path, text) in [
            ("billing-api.yml", has),
            ("application.yml", has),
            ("billing-api-staging.yml", has),
            ("billing-api-stage.properties", "RATE_API_URL=x\n"),
        ] {
            let files = [base.clone(), file(path, text)];
            assert_eq!(state(&files, "staging"), FitState::Has, "{path}");
        }
        // A comment is no setting.
        let off = file(
            "billing-api-staging.yml",
            "rate:\n  # api-url: x\n  other: 1\n",
        );
        assert_eq!(state(&[base, off], "staging"), FitState::Missing);
    }

    #[test]
    fn a_value_never_leaves() {
        let secret = "PRETEND-SECRET-1234";
        let text = format!("rate:\n  api-url: {secret}\n");
        let files = [file("billing-api.yml", &text)];
        let after = [app("rate:\n  api-url: ${RATE_API_URL}\n")];
        let sides = Sides {
            project: "billing-api",
            before: &[],
            after: &after,
            own: &after,
            other: &files,
            branch: "staging",
        };
        let fits = compare("p2", "billing-config", &sides).unwrap();
        assert_eq!(fits[0].there.as_deref(), Some("billing-api.yml:2"));
        assert_eq!(fits[0].place, format!("{APP}:5"));
        assert!(!format!("{fits:?}").contains(secret));
    }

    #[test]
    fn what_the_project_says_itself_or_had_before_is_not_asked_for() {
        let other = [file("billing-api.yml", "a: 1\n")];
        let before = [app("old:\n  url: ${OLD_URL}\n")];
        let after = [
            app("old:\n  url: ${OLD_URL}\nfee:\n  rate: 2\nwait: ${WAIT:30}\n"),
            file(
                "src/main/java/Fees.java",
                "@Value(\"${fee.rate}\") int rate;\n@Value(\"${tax.id}\") String id;\n",
            ),
        ];
        let sides = Sides {
            project: "billing-api",
            before: &before,
            after: &after,
            own: &after[..1],
            other: &other,
            branch: "staging",
        };
        let fits = compare("p2", "billing-config", &sides).unwrap();
        let names: Vec<_> = fits.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["tax.id"]);
        assert_eq!(fits[0].place, "src/main/java/Fees.java:2");
    }

    #[test]
    fn a_project_that_keeps_nothing_for_this_one_says_nothing() {
        let after = [app("rate: ${RATE_API_URL}\n")];
        let other = [file("web-app.yml", "a: 1\n")];
        let sides = Sides {
            project: "billing-api",
            before: &[],
            after: &after,
            own: &after,
            other: &other,
            branch: "staging",
        };
        assert_eq!(compare("p2", "web-config", &sides), None);
    }

    #[test]
    fn it_works_for_every_language_and_every_sort_of_file() {
        let code = [
            ("a.ts", "fetch(process.env.RATE_API_URL)"),
            ("a.py", "url = os.environ[\"RATE_API_URL\"]"),
            ("b.py", "url = os.getenv('RATE_API_URL')"),
            ("a.go", "url := os.Getenv(\"RATE_API_URL\")"),
            ("a.rs", "let url = std::env::var(\"RATE_API_URL\")?;"),
            ("a.rb", "url = ENV.fetch(\"RATE_API_URL\")"),
            ("a.php", "$url = env('RATE_API_URL');"),
            (
                "a.cs",
                "Environment.GetEnvironmentVariable(\"RATE_API_URL\")",
            ),
            ("A.java", "System.getenv(\"RATE_API_URL\")"),
            ("compose.yml", "url: ${RATE_API_URL}\n"),
        ];
        let compose = "services:\n  api:\n    environment:\n      - RATE_API_URL=x\n";
        let pod = "env:\n  - name: RATE_API_URL\n    value: x\n";
        let settings = [
            (".env.staging", "RATE_API_URL=x\n"),
            ("billing-api/staging.env", "export RATE_API_URL=x\n"),
            ("staging/compose.yml", compose),
            ("k8s/billing-api.yaml", pod),
        ];
        let state = |code: (&str, &str), other: &[FileText]| {
            let after = [file(code.0, code.1)];
            let sides = Sides {
                project: "billing-api",
                before: &[],
                after: &after,
                own: &[],
                other,
                branch: "staging",
            };
            let fits = compare("p2", "infra", &sides).unwrap_or_default();
            fits.first().map(|f| f.state)
        };
        let without = [file("billing-api/staging.env", "OTHER=1\n")];
        let elsewhere = [file("prod/billing-api.env", "RATE_API_URL=x\n")];
        for one in code {
            for (path, text) in settings {
                let found = state(one, &[file(path, text)]);
                assert_eq!(found, Some(FitState::Has), "{} {path}", one.0);
            }
            // The other project is about this one, and does not have it, or only for another place.
            assert_eq!(state(one, &without), Some(FitState::Missing), "{}", one.0);
            assert_eq!(state(one, &elsewhere), Some(FitState::Missing), "{}", one.0);
        }
        // With a usual value nobody has to set it.
        for usual in [
            ("a.py", "os.getenv(\"RATE_API_URL\", \"x\")"),
            ("b.py", "url = os.environ.get('RATE_API_URL') or 'x'"),
            ("a.ts", "process.env.RATE_API_URL ?? \"x\""),
            ("b.ts", "process.env[\"RATE_API_URL\"] || \"x\""),
            ("a.rb", "ENV[\"RATE_API_URL\"] || \"x\""),
            ("b.rb", "ENV.fetch(\"RATE_API_URL\") { \"x\" }"),
            (
                "a.rs",
                "std::env::var(\"RATE_API_URL\").unwrap_or_else(|_| x())",
            ),
            (
                "a.cs",
                "Environment.GetEnvironmentVariable(\"RATE_API_URL\") ?? \"x\"",
            ),
            ("a.php", "$url = getenv('RATE_API_URL') ?: 'x';"),
            (
                "A.java",
                "Optional.ofNullable(System.getenv(\"RATE_API_URL\")).orElse(\"x\")",
            ),
            ("compose.yml", "url: ${RATE_API_URL:-x}\n"),
            ("compose.yaml", "url: ${RATE_API_URL-x}\n"),
            // The computer or the tool has these.
            ("c.ts", "process.env.NODE_ENV; process.env.CI"),
            ("d.ts", "import.meta.env.DEV"),
            ("a.go", "os.Getenv(\"HOME\")"),
        ] {
            assert_eq!(state(usual, &without), None, "{usual:?}");
        }
        // The code asks whether it is there: nobody can say that it is missing.
        for asked in [
            (
                "a.go",
                "url := os.Getenv(\"RATE_API_URL\")\nif url == \"\" {\n",
            ),
            ("b.go", "url, ok := os.LookupEnv(\"RATE_API_URL\")"),
            ("a.ts", "if (process.env.RATE_API_URL) use()"),
            ("b.ts", "const on = process.env.RATE_API_URL === \"x\""),
            ("c.ts", "process.env.RATE_API_URL || \"\""),
            ("a.rs", "env::var(\"RATE_API_URL\").ok()"),
            ("application.yml", "url: ${RATE_API_URL:}\n"),
        ] {
            assert_eq!(state(asked, &without), Some(FitState::Unclear), "{asked:?}");
        }
        // What only looks like a usual value.
        for must in [
            ("a.rb", "ENV[\"RATE_API_URL\"] || raise(\"no url\")"),
            ("a.php", "$url = getenv('RATE_API_URL', true);"),
            ("compose.yml", "url: ${RATE_API_URL:?no url}\n"),
            (
                "b.ts",
                "process.env.RATE_API_URL ?? \"x\"; f(process.env.RATE_API_URL)",
            ),
        ] {
            assert_eq!(state(must, &without), Some(FitState::Missing), "{must:?}");
        }
        assert!(is_settings(".env") && !is_settings(".env.example"));
    }

    #[test]
    fn a_name_without_a_value_is_never_called_there() {
        let state = |path: &str, text: &str| said(&[file(path, text)], "staging")[0].0;
        for (path, text) in [
            (".env.staging", "RATE_API_URL=\n"),
            (".env.staging", "RATE_API_URL=\"\"\n"),
            (".env.staging", "RATE_API_URL=${RATE_API_URL}\n"),
            (".env.staging", "RATE_API_URL=$RATE_API_URL\n"),
            ("billing-api.yml", "RATE_API_URL: ${RATE_API_URL}\n"),
            ("billing-api.yml", "rate:\n  api-url:\nother: 1\n"),
            (
                "k8s/billing-api.yaml",
                "env:\n  - name: RATE_API_URL\n    value: \"\"\n",
            ),
            (
                "billing-api.yaml",
                "env:\n  RATE_API_URL: \"{{ .Values.rate }}\"\n",
            ),
        ] {
            assert_eq!(state(path, text), FitState::Unclear, "{path} {text}");
        }
        for (path, text) in [
            (".env.staging", "RATE_API_URL=https://${HOST:-a}/x\n"),
            (
                "k8s/billing-api.yaml",
                "env:\n  - name: RATE_API_URL\n    valueFrom:\n      secretKeyRef:\n        name: rates\n",
            ),
            (
                "billing-api.yaml",
                "env:\n  RATE_API_URL:\n    from: rates\n",
            ),
            ("billing-api.yml", "rate:\n  api-url:\n    - a\n    - b\n"),
        ] {
            assert_eq!(state(path, text), FitState::Has, "{path} {text}");
        }
        // An empty one for this place wins over one for all.
        let both = [
            file("billing-api.yml", "RATE_API_URL: x\n"),
            file("billing-api-staging.yml", "RATE_API_URL:\n"),
        ];
        assert_eq!(said(&both, "staging")[0].0, FitState::Unclear);
    }

    #[test]
    fn routes_of_other_tools_are_known_too() {
        let after = [
            file("src/a.ts", "router.get(\"/rates\", list)"),
            file("b.py", "@app.post(\"/fees\")\ndef add(): ..."),
        ];
        let other = [file("nginx.conf", "location /rates {\n}\n")];
        let sides = Sides {
            project: "billing-api",
            before: &[],
            after: &after,
            own: &[],
            other: &other,
            branch: "staging",
        };
        let fits = compare("p2", "gateway", &sides).unwrap();
        let said: Vec<_> = fits.iter().map(|f| (f.name.as_str(), f.state)).collect();
        assert_eq!(
            said,
            [("/fees", FitState::Unclear), ("/rates", FitState::Has)]
        );
    }

    #[test]
    fn a_new_route_is_looked_up_in_the_gateway_and_never_called_missing() {
        let gateway = "routes:\n  - id: billing\n    predicates:\n      - Path=/api/invoices/**\n";
        let other = [file("gateway.yml", gateway)];
        let code =
            "@RequestMapping(\"/invoices\")\nclass A {\n@GetMapping(\"/{id}\")\nvoid a();\n}\n";
        let more = "class B {\n@PostMapping(\"/rates\")\nvoid b();\n}\n";
        let after = [file("src/A.java", code), file("src/B.java", more)];
        let sides = Sides {
            project: "billing-api",
            before: &[],
            after: &after,
            own: &[],
            other: &other,
            branch: "staging",
        };
        let fits = compare("p2", "billing-config", &sides).unwrap();
        let said: Vec<_> = fits.iter().map(|f| (f.name.as_str(), f.state)).collect();
        assert_eq!(
            said,
            [
                ("/rates", FitState::Unclear),
                ("/invoices/{id}", FitState::Has)
            ]
        );
    }
}
