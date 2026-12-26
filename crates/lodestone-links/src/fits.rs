//! Whether another project has what a change needs from it: settings that are new, and routes that a gateway has to know.
//! It knows the usual ways of many languages and tools, and says nothing where it knows none. Only names, files and lines
//! leave this module. A value is never kept, because it can be a secret.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use lodestone_domain::walk::{Fit, FitState};
use regex::Regex;

use crate::comments::without_comments;
use crate::flat;
use crate::lines::Lines;
use crate::service::{self, is_named_after, PROFILES};
use crate::source::pattern;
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

/// `${NAME}` and `${NAME:the usual}`.
static HOLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{([A-Za-z][\w.\-]*)(:[^}]*)?\}"));
/// `process.env.NAME`, and what stands behind it when there is a usual value.
static DOTTED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"\b(?:process|import\.meta)\.env\.([A-Z][A-Z0-9_]*)\b(\s*(?:\|\||\?\?))?")
});
/// `os.getenv("NAME")`, `os.environ["NAME"]`, `env::var("NAME")`, `ENV.fetch("NAME")` and the like. The last part is there when
/// a usual value follows.
static CALLED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?:\b(?:getenv|Getenv|LookupEnv|environ|environ\.get|env|env\.get|env::var|env::var_os|ENV|ENV\.fetch",
        r"|environment|get_env|GetEnvironmentVariable)|\benv!|\$_ENV)",
        r#"\s*[(\[]\s*["']([A-Z][A-Z0-9_]*)["']\s*(,)?"#,
    ))
});
/// `NAME=value`, `NAME: value` and `- NAME=value`, as in files with an environment, Compose and Kubernetes.
static SET: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?m)^\s*(?:-\s+|export\s+)?["']?([A-Z][A-Z0-9_]*)["']?\s*[=:]"#));
/// `- name: NAME` of Kubernetes.
static NAMED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?m)^\s*(?:-\s+)?name:\s*["']?([A-Z][A-Z0-9_]*)["']?\s*$"#));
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
fn plain(name: &str) -> String {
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

/// The keys of a file with settings, each with whether it says a value of its own.
fn keys(path: &str, text: &str) -> Vec<(String, bool)> {
    let entries = match ending(path) {
        "yml" | "yaml" => flat::yaml_to(text, MAX_KEYS),
        _ => service::properties(text),
    };
    let own = |value: &str| !value.is_empty() && !value.contains("${");
    let entries = entries.into_iter();
    entries
        .map(|(keys, value)| (keys.join("."), own(&value)))
        .collect()
}

/// The names that a file sets for the environment of a program, as they are written.
fn set_in(text: &str) -> Vec<&str> {
    let found = SET.captures_iter(text).chain(NAMED.captures_iter(text));
    found
        .filter_map(|c| c.get(1).map(|name| name.as_str()))
        .collect()
}

/// Something that a project needs from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    name: String,
    /// It names a whole group of settings.
    is_group: bool,
    place: String,
}

/// The names between `${` and `}`. One with a usual value works without anybody.
fn holes(text: &str) -> Vec<&str> {
    let found = HOLE.captures_iter(text).filter(|c| c.get(2).is_none());
    found
        .filter_map(|c| c.get(1).map(|name| name.as_str()))
        .collect()
}

/// What some files need, by the plain name.
fn wanted(files: &[FileText]) -> BTreeMap<String, Wanted> {
    let mut all = BTreeMap::new();
    for FileText { path, text } in files {
        let text = &without_comments(path, text);
        let mut names: Vec<(&str, bool)> = vec![];
        if is_settings(path) {
            names.extend(holes(text).into_iter().map(|name| (name, false)));
        } else {
            for sign in [&DOTTED, &CALLED] {
                let found = sign.captures_iter(text).filter(|c| c.get(2).is_none());
                names.extend(found.filter_map(|c| c.get(1).map(|n| (n.as_str(), false))));
            }
        }
        if matches!(ending(path), "java" | "kt") {
            let values = VALUE.captures_iter(text).filter_map(|c| c.get(1));
            let inside = values.flat_map(|value| holes(value.as_str()));
            names.extend(inside.map(|name| (name, false)));
            let groups = GROUP.captures_iter(text).filter_map(|c| c.get(1));
            names.extend(groups.map(|group| (group.as_str(), true)));
        }
        let mut lines = Lines::new(path, text);
        for (name, is_group) in names {
            let place = lines.place(name);
            all.entry(plain(name)).or_insert_with(|| Wanted {
                name: name.to_owned(),
                is_group,
                place,
            });
        }
    }
    all
}

/// The routes that some files serve, each with its place.
fn served(files: &[FileText]) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for FileText { path, text } in files.iter().filter(|f| !is_settings(&f.path)) {
        let text = &without_comments(path, text);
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
        let sets = || set_in(&f.text).iter().any(|n| used.contains(&plain(n)));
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
            .filter(|(_, has_value)| *has_value)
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
    place: String,
}

fn given_in(FileText { path, text }: &FileText) -> Vec<Given> {
    let text = &without_comments(path, text);
    let mut lines = Lines::new(path, text);
    let mut add = |name: &str, shown: &str| Given {
        plain: plain(name),
        profile: profile(path).map(str::to_owned),
        place: lines.place(shown),
    };
    let mut all = vec![];
    for (key, _) in keys(path, text) {
        let shown = match ending(path) {
            "yml" | "yaml" => key.rsplit('.').next().unwrap_or(&key),
            _ => key.as_str(),
        };
        all.push(add(&key, shown));
    }
    for name in set_in(text) {
        all.push(add(name, name));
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
        profile.is_none_or(|p| places.contains(&p))
    };
    if let Some(here) = found.iter().find(is_here) {
        let words = format!("{project} has {name}.");
        return (FitState::Has, Some(here.place.clone()), words);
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
            ("a.ts", "process.env.RATE_API_URL ?? \"x\""),
        ] {
            assert_eq!(state(usual, &without), None);
        }
        assert!(is_settings(".env") && !is_settings(".env.example"));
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
