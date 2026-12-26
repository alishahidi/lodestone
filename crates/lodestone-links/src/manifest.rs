//! The packages that a project gives and uses, from the files of its build tools.

use std::collections::HashMap;
use std::sync::LazyLock;

use quick_xml::events::Event;
use quick_xml::Reader;
use regex::Regex;
use serde_json::Value;
use toml::{Table, Value as Toml};

use crate::source::pattern;

/// Where packages with the same name are the same package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Registry {
    Npm,
    Cargo,
    Python,
    Go,
    /// Maven and Gradle.
    Java,
}

/// A package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Package {
    pub(crate) registry: Registry,
    /// The group of a Java package, when it is known.
    pub(crate) group: Option<String>,
    pub(crate) name: String,
}

impl Package {
    fn new(registry: Registry, name: impl Into<String>) -> Self {
        Self {
            registry,
            group: None,
            name: name.into(),
        }
    }

    fn java(group: Option<String>, name: impl Into<String>) -> Self {
        Self {
            group,
            ..Self::new(Registry::Java, name)
        }
    }

    /// Its name for people.
    pub(crate) fn title(&self) -> String {
        match &self.group {
            Some(group) => format!("{group}:{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// What a manifest says.
#[derive(Debug, Default)]
pub(crate) struct Manifest {
    pub(crate) gives: Vec<Package>,
    pub(crate) uses: Vec<Package>,
    /// The group of every package of this Gradle project.
    pub(crate) group: Option<String>,
    /// Names of the parts of a Gradle project. They mean something only with a group.
    pub(crate) parts: Vec<String>,
}

/// Whether a file of this name is a manifest.
pub(crate) fn is_manifest(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    [
        "package.json",
        "Cargo.toml",
        "pyproject.toml",
        "go.mod",
        "pom.xml",
    ]
    .contains(&name)
        || name.ends_with(".gradle")
        || name.ends_with(".gradle.kts")
        || name.ends_with(".versions.toml")
        || name == GRADLE_PROPERTIES
        || is_requirements(path)
}

/// Where Gradle projects often say their group.
const GRADLE_PROPERTIES: &str = "gradle.properties";

/// Such as `requirements.txt`, `requirements-dev.txt` and `requirements/base.txt`.
pub(crate) fn is_requirements(path: &str) -> bool {
    let mut names = path.rsplit('/');
    let is_named = names.next().is_some_and(|n| n.starts_with("requirements"));
    path.ends_with(".txt") && (is_named || names.next() == Some("requirements"))
}

/// Reads a manifest. The error says that it is broken.
pub(crate) fn read(path: &str, text: &str) -> Result<Manifest, ()> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let toml = || text.parse::<Table>().map_err(drop);
    match name {
        "package.json" => npm(&serde_json::from_str(text).map_err(drop)?),
        "Cargo.toml" => Ok(cargo(&toml()?)),
        "pyproject.toml" => Ok(python(&toml()?)),
        "go.mod" => Ok(go(text)),
        "pom.xml" => maven(text),
        _ if name.ends_with(".versions.toml") => Ok(catalog(&toml()?)),
        GRADLE_PROPERTIES => Ok(gradle_properties(text)),
        _ if is_requirements(path) => Ok(requirements(text)),
        _ => Ok(gradle(text)),
    }
}

fn npm(all: &Value) -> Result<Manifest, ()> {
    let all = all.as_object().ok_or(())?;
    let mut found = Manifest::default();
    if let Some(name) = all.get("name").and_then(Value::as_str) {
        found.gives.push(Package::new(Registry::Npm, name));
    }
    for kind in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        let Some(used) = all.get(kind).and_then(Value::as_object) else {
            continue;
        };
        for (name, version) in used {
            // `"cash": "npm:@acme/money@^2"` is @acme/money under another name.
            let alias = version.as_str().and_then(|v| v.strip_prefix("npm:"));
            let name = alias.map_or(name.as_str(), |real| match real.rfind('@') {
                Some(at) if at > 0 => &real[..at],
                _ => real,
            });
            found.uses.push(Package::new(Registry::Npm, name));
        }
    }
    Ok(found)
}

/// A table below others.
fn table<'a>(from: &'a Table, path: &[&str]) -> Option<&'a Table> {
    path.iter()
        .try_fold(from, |table, name| table.get(*name)?.as_table())
}

fn text_at<'a>(from: &'a Table, path: &[&str], name: &str) -> Option<&'a str> {
    table(from, path)?.get(name)?.as_str()
}

fn cargo(all: &Table) -> Manifest {
    let mut found = Manifest::default();
    if let Some(name) = text_at(all, &["package"], "name") {
        found.gives.push(Package::new(Registry::Cargo, name));
    }
    let mut places = vec![all];
    places.extend(all.get("workspace").and_then(Toml::as_table));
    if let Some(targets) = all.get("target").and_then(Toml::as_table) {
        places.extend(targets.values().filter_map(Toml::as_table));
    }
    for place in places {
        for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
            for (name, version) in table(place, &[kind]).into_iter().flatten() {
                let real = version.get("package").and_then(Toml::as_str);
                let name = real.unwrap_or(name);
                found.uses.push(Package::new(Registry::Cargo, name));
            }
        }
    }
    found
}

/// Python takes `Acme.Money` and `acme_money` for one name.
fn python_package(name: &str) -> Option<Package> {
    let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || "._-".contains(c)));
    let name = name[..end.unwrap_or(name.len())].to_lowercase();
    let words: Vec<&str> = name
        .split(['.', '_', '-'])
        .filter(|w| !w.is_empty())
        .collect();
    (!words.is_empty()).then(|| Package::new(Registry::Python, words.join("-")))
}

fn python(all: &Table) -> Manifest {
    let mut found = Manifest::default();
    let poetry = ["tool", "poetry"];
    let own = text_at(all, &["project"], "name").or_else(|| text_at(all, &poetry, "name"));
    found.gives.extend(own.and_then(python_package));

    let mut add = |list: Option<&Toml>| {
        let lines = list.and_then(Toml::as_array).into_iter().flatten();
        let names = lines.filter_map(Toml::as_str);
        found.uses.extend(names.filter_map(python_package));
    };
    add(table(all, &["project"]).and_then(|p| p.get("dependencies")));
    for groups in [
        table(all, &["project", "optional-dependencies"]),
        table(all, &["dependency-groups"]),
    ] {
        groups
            .into_iter()
            .flat_map(Table::values)
            .for_each(|list| add(Some(list)));
    }

    let mut places: Vec<&Table> = table(all, &poetry).into_iter().collect();
    let groups = table(all, &["tool", "poetry", "group"]);
    places.extend(
        groups
            .into_iter()
            .flat_map(Table::values)
            .filter_map(Toml::as_table),
    );
    for place in places {
        for kind in ["dependencies", "dev-dependencies"] {
            let names = table(place, &[kind]).into_iter().flat_map(Table::keys);
            found
                .uses
                .extend(names.filter_map(|name| python_package(name)));
        }
    }
    found
}

fn requirements(text: &str) -> Manifest {
    let lines = text.lines().map(str::trim);
    // The others are options, notes and addresses.
    let named = lines.filter(|l| l.starts_with(|c: char| c.is_ascii_alphanumeric()));
    let named = named.filter(|l| !l.contains("://") || l.contains(" @ "));
    Manifest {
        uses: named.filter_map(python_package).collect(),
        ..Default::default()
    }
}

fn go(text: &str) -> Manifest {
    let mut found = Manifest::default();
    let mut in_list = false;
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default();
        let words: Vec<&str> = line.split_whitespace().collect();
        let used = match words.as_slice() {
            ["module", name] => {
                let name = name.trim_matches('"');
                found.gives.push(Package::new(Registry::Go, name));
                continue;
            }
            ["require", "("] => {
                in_list = true;
                continue;
            }
            [")"] => {
                in_list = false;
                continue;
            }
            ["require", name, _version] => name,
            [name, _version] if in_list => name,
            _ => continue,
        };
        found.uses.push(Package::new(Registry::Go, *used));
    }
    found
}

/// Deeper than any real one.
const MAX_XML: usize = 64;

fn maven(text: &str) -> Result<Manifest, ()> {
    let mut reader = Reader::from_str(text);
    let mut above: Vec<String> = vec![];
    let mut found = Manifest::default();
    let (mut own, mut parent) = ((None, None), (None, None));
    let mut used = (None, None);
    let mut all_used = vec![];
    let mut properties: HashMap<String, String> = HashMap::new();
    loop {
        match reader.read_event().map_err(drop)? {
            Event::Start(tag) => {
                above.push(tag.local_name().as_ref().to_owned());
                if above.len() > MAX_XML {
                    return Err(());
                }
            }
            Event::Text(text) => {
                let text = text.xml10_content().trim().to_owned();
                let text = (!text.is_empty()).then_some(text);
                let path: Vec<&str> = above.iter().map(String::as_str).collect();
                let slot = match path.as_slice() {
                    ["project", "groupId"] => &mut own.0,
                    ["project", "artifactId"] => &mut own.1,
                    ["project", "parent", "groupId"] => &mut parent.0,
                    ["project", "parent", "artifactId"] => &mut parent.1,
                    ["project", "properties", name] => {
                        let name = (*name).to_owned();
                        properties.extend(text.map(|text| (name, text)));
                        continue;
                    }
                    [.., "dependencies", "dependency", "groupId"] => &mut used.0,
                    [.., "dependencies", "dependency", "artifactId"] => &mut used.1,
                    _ => continue,
                };
                *slot = text.or(slot.take());
            }
            Event::End(_) => {
                if above.pop().as_deref() == Some("dependency") {
                    if let (group, Some(name)) = std::mem::take(&mut used) {
                        all_used.push((group, name));
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    // A name can be a property of the same file. `${project.groupId}` is none of them, and says nothing here.
    let known = |text: Option<String>| {
        let text = text?;
        let name = text.strip_prefix("${").and_then(|t| t.strip_suffix('}'));
        let text = name.map_or(Some(&text), |name| properties.get(name))?;
        (!text.contains('$')).then(|| text.clone())
    };
    let own = (known(own.0), known(own.1));
    let parent = (known(parent.0), known(parent.1));
    let own_group = own.0.or(parent.0.clone());
    if let (Some(name), Some(_)) = (own.1, &own_group) {
        found.gives.push(Package::java(own_group.clone(), name));
    }
    // One without a group that is known is a part of the project itself, such as `${project.groupId}`.
    let used = all_used.into_iter();
    let used = used.filter_map(|(group, name)| {
        Some(Package::java(
            known(group).or(own_group.clone()),
            known(Some(name))?,
        ))
    });
    found.uses.extend(used);
    if let (Some(group), Some(name)) = parent {
        found.uses.push(Package::java(Some(group), name));
    }
    Ok(found)
}

static ROOT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?m)^\s*rootProject\.name\s*=\s*["']([^"'$]+)["']"#));
static GROUP: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?m)^\s*group\s*=?\s*["']([^"'$]+)["']"#));
static PART: LazyLock<Regex> = LazyLock::new(|| pattern(r#"["']:(?:[\w.-]+:)*([\w.-]+)["']"#));
static USED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"["']([\w.-]+):([\w.-]+)(?::[^"'\s]*)?["']"#));

fn gradle(text: &str) -> Manifest {
    let first = |regex: &Regex| Some(regex.captures(text)?[1].to_owned());
    let root = first(&ROOT);
    let is_settings = root.is_some() || text.contains("include");
    let parts = PART.captures_iter(text).filter(|_| is_settings);
    Manifest {
        gives: root
            .into_iter()
            .map(|name| Package::java(None, name))
            .collect(),
        uses: USED
            .captures_iter(text)
            .map(|c| Package::java(Some(c[1].to_owned()), &c[2]))
            .collect(),
        group: first(&GROUP),
        parts: parts.map(|c| c[1].to_owned()).collect(),
    }
}

fn gradle_properties(text: &str) -> Manifest {
    let lines = text.lines().filter_map(|line| line.split_once('='));
    let mut groups = lines.filter(|(name, _)| name.trim() == "group");
    Manifest {
        group: groups.next().map(|(_, group)| group.trim().to_owned()),
        ..Default::default()
    }
}

fn catalog(all: &Table) -> Manifest {
    let libraries = table(all, &["libraries"])
        .into_iter()
        .flat_map(Table::values);
    let uses = libraries.filter_map(|library| {
        let of = |name: &str| library.get(name).and_then(Toml::as_str);
        if let (Some(group), Some(name)) = (of("group"), of("name")) {
            return Some(Package::java(Some(group.to_owned()), name));
        }
        let mut words = library.as_str().or_else(|| of("module"))?.split(':');
        let (group, name) = (words.next()?, words.next()?);
        Some(Package::java(Some(group.to_owned()), name))
    });
    Manifest {
        uses: uses.collect(),
        ..Default::default()
    }
}
