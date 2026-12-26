//! What a message names, found by rules: the project, its links, branches, items of the library, and whether a document is
//! wanted. It costs nothing and is there while the user writes. A name that is also an everyday word counts only where the
//! words around it say that it is one, because a wrong guess costs more trust than a missing one.

use serde::{Deserialize, Serialize};

use crate::entities::Id;
use crate::library::LibraryKind;

/// A project that a message can mean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownProject {
    /// Its id.
    pub id: Id,
    /// Its name.
    pub name: String,
}

/// A link of the project to another one, seen from the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownLink {
    /// The other project.
    pub project_id: Id,
    /// What speaks for it, as a sentence for the user.
    pub why: String,
    /// The user kept it. Else it was only found.
    pub is_kept: bool,
    /// The files name the other project's thing itself.
    pub is_sure: bool,
}

/// An item of the library that a message can ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownItem {
    /// Its id.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: LibraryKind,
}

/// A project that belongs to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RelatedProject {
    /// Its id.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// It is used. Else it is only offered.
    pub is_on: bool,
    /// It comes from a link and not from the words.
    pub is_linked: bool,
    /// Why it is here, as a sentence for the user.
    pub why: String,
}

/// A branch that belongs to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RelatedBranch {
    /// Its name.
    pub name: String,
    /// It is the one that is checked out.
    pub is_here: bool,
    /// The message names it.
    pub is_named: bool,
}

/// An item of the library that a message asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RelatedItem {
    /// Its id.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: LibraryKind,
}

/// What belongs to a message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Related {
    /// The project that it is sent to. `None` when there is none at all.
    pub project: Option<RelatedProject>,
    /// Other projects, those that are used first.
    pub others: Vec<RelatedProject>,
    /// The branch that is checked out, and those that the message names.
    pub branches: Vec<RelatedBranch>,
    /// Items of the library that the message names.
    pub uses: Vec<RelatedItem>,
    /// The words that ask for a document. `None` when none is wanted.
    pub document: Option<String>,
}

/// Words before a name that make it a project.
const BEFORE_PROJECT: [&str; 11] = [
    "in",
    "project",
    "repo",
    "repository",
    "service",
    "پروژه",
    "پروژهٔ",
    "سرویس",
    "توی",
    "تو",
    "در",
];
/// Words after a name that make it a project.
const AFTER_PROJECT: [&str; 4] = ["project", "repo", "repository", "service"];
/// Words before a name that make it a branch.
const BEFORE_BRANCH: [&str; 20] = [
    "into", "onto", "from", "branch", "merge", "pull", "get", "bring", "on", "to", "rebase",
    "برنچ", "شاخه", "از", "روی", "رو", "توی", "تو", "به", "مرج",
];
/// Words after a name that make it a branch.
const AFTER_BRANCH: [&str; 5] = ["branch", "into", "onto", "برنچ", "شاخه"];
/// Marks of the object in Persian. They make a name a branch only beside a word of git.
const OBJECT: [&str; 2] = ["رو", "را"];
/// Words that say that a message is about git.
const GIT: [&str; 10] = [
    "merge",
    "pull",
    "rebase",
    "push",
    "branch",
    "مرج",
    "پول",
    "پوش",
    "بیار",
    "بیاور",
];
/// Words around a name that make it an item of the library.
const BEFORE_ITEM: [&str; 9] = [
    "use",
    "using",
    "with",
    "skill",
    "agent",
    "plugin",
    "با",
    "مهارت",
    "ایجنت",
];
/// See [`BEFORE_ITEM`].
const AFTER_ITEM: [&str; 4] = ["skill", "agent", "plugin", "server"];

/// One word of a message.
struct Word<'a> {
    /// As it was written.
    raw: &'a str,
    /// Without capital letters and signs around it.
    text: String,
    /// The user chose it from a list: it was written with `@` or `/` before it.
    is_chosen: bool,
}

fn words_of(text: &str) -> Vec<Word<'_>> {
    // Signs that end a word but can stand in the middle of a name.
    let is_edge = |c: char| !c.is_alphanumeric() && c != '_';
    let is_gap = |c: char| c.is_whitespace() || ",;:!?()[]{}\"`«»،؛؟“”".contains(c);
    let parts = text.split(is_gap).filter(|raw| !raw.is_empty());
    let words = parts.map(|raw| Word {
        raw,
        text: raw.trim_matches(is_edge).to_lowercase().replace('’', "'"),
        is_chosen: raw.starts_with(['@', '/']) && raw.chars().count() > 1,
    });
    words.filter(|w| !w.text.is_empty()).collect()
}

/// Whether nobody would write the name by accident.
fn is_special(name: &str) -> bool {
    name.trim()
        .contains(|c: char| "-_/.".contains(c) || c.is_ascii_digit() || c.is_whitespace())
}

/// Where a message has a name, and how many words it takes.
fn places(words: &[Word], name: &str) -> Vec<(usize, usize)> {
    let name: Vec<String> = words_of(name).into_iter().map(|w| w.text).collect();
    if name.is_empty() {
        return Vec::new();
    }
    let is_it = |at: &usize| {
        let here = words[*at..].iter().map(|w| &w.text);
        here.take(name.len()).eq(name.iter())
    };
    let all = (0..words.len()).filter(is_it);
    all.map(|at| (at, name.len())).collect()
}

/// Whether a message means the thing with this name.
fn is_named(words: &[Word], name: &str, before: &[&str], after: &[&str]) -> bool {
    let is_in = |at: Option<usize>, list: &[&str]| {
        let word = at.and_then(|at| words.get(at));
        word.is_some_and(|w| list.contains(&w.text.as_str()))
    };
    places(words, name).into_iter().any(|(at, len)| {
        is_special(name)
            || words[at].is_chosen
            || is_in(at.checked_sub(1), before)
            || is_in(Some(at + len), after)
    })
}

/// Finds the project that a message is for. `projects` are all of the workspace, the last used first, and `open` is the one
/// that the user looks at.
pub fn project_of(
    text: &str,
    projects: &[KnownProject],
    open: Option<&str>,
) -> Option<RelatedProject> {
    let found = |p: &KnownProject, why: &str| RelatedProject {
        id: p.id.clone(),
        name: p.name.clone(),
        is_on: true,
        is_linked: false,
        why: why.to_owned(),
    };
    if let Some(here) = projects.iter().find(|p| Some(p.id.as_str()) == open) {
        return Some(found(here, "It is the project that is open."));
    }
    let words = words_of(text);
    // The one that is named first is what the message begins with. The others belong to it.
    let named = projects.iter().filter_map(|p| {
        let is_it = is_named(&words, &p.name, &BEFORE_PROJECT, &AFTER_PROJECT);
        let first = places(&words, &p.name).first().map(|(at, _)| *at);
        first.filter(|_| is_it).map(|at| (at, p))
    });
    if let Some((_, project)) = named.min_by_key(|(at, _)| *at) {
        return Some(found(project, "You name it."));
    }
    let last = projects.first()?;
    Some(found(last, "You worked on it last."))
}

/// Finds what belongs to a message for `project`. `links` are those of the project, `branches` every branch of it, `here` the
/// one that is checked out, and `items` what is on for the project in the library.
pub fn detect(
    text: &str,
    project: RelatedProject,
    projects: &[KnownProject],
    links: &[KnownLink],
    (branches, here): (&[String], Option<&str>),
    items: &[KnownItem],
) -> Related {
    let words = words_of(text);
    let mut others: Vec<RelatedProject> = Vec::new();
    for other in projects.iter().filter(|p| p.id != project.id) {
        let is_said = is_named(&words, &other.name, &BEFORE_PROJECT, &AFTER_PROJECT);
        let own = links.iter().filter(|l| l.project_id == other.id);
        // The strongest link says why.
        let link = own.max_by_key(|l| (l.is_kept, l.is_sure));
        let (is_on, is_linked, why) = match (is_said, link) {
            (true, _) => (true, false, "You name it.".to_owned()),
            (false, Some(link)) => (link.is_kept || link.is_sure, true, link.why.clone()),
            (false, None) => continue,
        };
        others.push(RelatedProject {
            id: other.id.clone(),
            name: other.name.clone(),
            is_on,
            is_linked,
            why,
        });
    }
    others.sort_by_key(|p| (!p.is_on, p.is_linked));
    let is_git = words.iter().any(|w| GIT.contains(&w.text.as_str()));
    let mut after = AFTER_BRANCH.to_vec();
    if is_git {
        after.extend(OBJECT);
    }
    let named = |name: &str| is_named(&words, name, &BEFORE_BRANCH, &after);
    let mut found: Vec<RelatedBranch> = Vec::new();
    for name in here.into_iter().chain(branches.iter().map(String::as_str)) {
        let (is_here, is_named) = (here == Some(name), named(name));
        if (is_here || is_named) && !found.iter().any(|b| b.name == name) {
            found.push(RelatedBranch {
                name: name.to_owned(),
                is_here,
                is_named,
            });
        }
    }
    let uses = items
        .iter()
        .filter(|i| is_named(&words, &i.name, &BEFORE_ITEM, &AFTER_ITEM))
        .map(|i| RelatedItem {
            id: i.id.clone(),
            name: i.name.clone(),
            kind: i.kind,
        });
    Related {
        project: Some(project),
        others,
        branches: found,
        uses: uses.collect(),
        document: document(&words),
    }
}

/// Words that make a document.
const WRITE: [&str; 11] = [
    "create", "write", "make", "add", "generate", "prepare", "produce", "draft", "update", "give",
    "need",
];
/// Words for a document.
const DOCUMENT: [&str; 5] = ["document", "documents", "doc", "docs", "documentation"];
/// Words after "document" that make it a thing of the program.
const PART_OF_CODE: [&str; 20] = [
    "table", "upload", "uploads", "endpoint", "api", "page", "type", "types", "model", "service",
    "screen", "list", "class", "button", "entity", "store", "viewer", "id", "field", "parser",
];
/// Words after "document" that make it something to do.
const WHAT: [&str; 7] = ["it", "this", "that", "what", "them", "everything", "how"];
/// Words that forbid it.
const NOT: [&str; 7] = ["no", "not", "don't", "dont", "without", "never", "بدون"];
/// The same in Persian: how a word for a document begins, what makes one, and what forbids it.
const DOCUMENT_FA: [&str; 3] = ["مستند", "داکیومنت", "سند"];
/// See [`DOCUMENT_FA`].
const WRITE_FA: [&str; 8] = [
    "بنویس",
    "بساز",
    "کن",
    "درست",
    "ایجاد",
    "تهیه",
    "آماده",
    "بده",
];
/// See [`DOCUMENT_FA`].
const NOT_FA: [&str; 4] = ["نکن", "ننویس", "نساز", "نمی‌خواهم"];

/// The words of a message that ask for a document.
fn document(words: &[Word]) -> Option<String> {
    let is = |at: usize, list: &[&str]| {
        words
            .get(at)
            .is_some_and(|w| list.contains(&w.text.as_str()))
    };
    let quote = |from: usize, to: usize| {
        let raw = words[from..=to].iter().map(|w| w.raw);
        Some(raw.collect::<Vec<_>>().join(" "))
    };
    for at in 0..words.len() {
        // Only words near by belong to it.
        let near = at.saturating_sub(4);
        if (at.saturating_sub(6)..at).any(|i| is(i, &NOT)) {
            continue;
        }
        let verb = (near..at).rev().find(|i| is(*i, &WRITE));
        if is(at, &DOCUMENT) {
            if is(at, &["document"]) && is(at + 1, &WHAT) {
                return quote(at, at + 1);
            }
            if let Some(verb) = verb.filter(|_| !is(at + 1, &PART_OF_CODE)) {
                return quote(verb, at);
            }
        }
        if is(at, &["down"]) {
            if let Some(verb) = (near..at).find(|i| is(*i, &["write"])) {
                return quote(verb, at);
            }
        }
        let is_persian = DOCUMENT_FA.iter().any(|d| words[at].text.starts_with(d));
        let after = at + 1..(at + 5).min(words.len());
        if is_persian && !after.clone().any(|i| is(i, &NOT_FA)) {
            if let Some(verb) = after.clone().find(|i| is(*i, &WRITE_FA)) {
                return quote(at, verb);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projects(names: &[&str]) -> Vec<KnownProject> {
        let one = |name: &&str| KnownProject {
            id: format!("id-{name}"),
            name: (*name).to_owned(),
        };
        names.iter().map(one).collect()
    }

    fn link(name: &str, is_kept: bool, is_sure: bool) -> KnownLink {
        KnownLink {
            project_id: format!("id-{name}"),
            why: "application.yml:4 names it.".into(),
            is_kept,
            is_sure,
        }
    }

    /// Everything of the invented workspace.
    fn found(text: &str, open: Option<&str>) -> Related {
        let all = projects(&[
            "web-app",
            "billing-api",
            "billing-config",
            "api",
            "Acme Site",
        ]);
        let links = [
            link("billing-config", false, true),
            link("web-app", false, false),
        ];
        let branches = ["main", "staging", "test", "fix/currency-rate"].map(str::to_owned);
        let item = |name: &str, kind| KnownItem {
            id: format!("id-{name}"),
            name: name.to_owned(),
            kind,
        };
        let items = [
            item("release-notes", LibraryKind::Skill),
            item("reviewer", LibraryKind::Agent),
        ];
        let project = project_of(text, &all, open).expect("there are projects");
        let git = (&branches[..], Some("fix/currency-rate"));
        detect(text, project, &all, &links, git, &items)
    }

    fn named(found: &Related) -> Vec<&str> {
        let named = found.branches.iter().filter(|b| b.is_named);
        named.map(|b| b.name.as_str()).collect()
    }

    #[test]
    fn one_rough_message_finds_all_that_belongs_to_it() {
        let text = "merge staging into this fix/currency-rate\nalso tell me what this changed and are its safe, \
                    and also test it too\nand create a document for it";
        let found = found(text, Some("id-billing-api"));
        assert_eq!(found.project.as_ref().unwrap().name, "billing-api");
        let on = |on: bool| {
            let some = found.others.iter().filter(move |p| p.is_on == on);
            some.map(|p| p.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(on(true), ["billing-config"]);
        assert_eq!(on(false), ["web-app"], "not sure, so it is only offered");
        assert!(found
            .others
            .iter()
            .all(|p| p.is_linked && !p.why.is_empty()));
        // "test it" is no branch, although there is one with that name.
        assert_eq!(named(&found), ["fix/currency-rate", "staging"]);
        assert!(found.branches[0].is_here);
        assert_eq!(found.document.as_deref(), Some("create a document"));
        assert!(found.uses.is_empty());
    }

    #[test]
    fn a_project_is_the_open_one_then_a_named_one_then_the_last_one() {
        for (text, open, name) in [
            (
                "Fix the total in billing-config",
                Some("id-billing-api"),
                "billing-api",
            ),
            ("Fix the total in billing-api", None, "billing-api"),
            ("Fix the total", None, "web-app"),
            ("BILLING-API: fix the total.", None, "billing-api"),
            ("The api answers with 500", None, "web-app"),
            ("In api, round the total", None, "api"),
            ("the api project is slow", None, "api"),
            ("@api is slow", None, "api"),
            ("توی api جمع را درست کن", None, "api"),
            ("پروژه billing-api را تست کن", None, "billing-api"),
            ("Make the Acme site faster", None, "Acme Site"),
            (
                "First billing-config, then billing-api",
                None,
                "billing-config",
            ),
            // Only a part of a longer name.
            ("Look at billing-api-old", None, "web-app"),
        ] {
            let found = found(text, open).project.unwrap();
            assert_eq!(found.name, name, "{text}");
        }
        // A project that is named beside the open one is used, whatever the links say.
        let found = found("Change web-app too", Some("id-billing-api"));
        assert!(found.others[0].name == "web-app" && found.others[0].is_on);
        assert_eq!(project_of("Fix it", &[], None), None);
    }

    #[test]
    fn a_branch_is_named_only_where_the_words_mean_one() {
        for (text, branches) in [
            ("test it", &[][..]),
            ("run the test and tell me", &[]),
            ("the main reason is the rounding", &[]),
            ("merge test into main", &["main", "test"]),
            ("bring main in", &["main"]),
            ("Open a pull request to staging.", &["staging"]),
            ("what is on the staging branch?", &["staging"]),
            ("staging رو توی این برنچ مرج کن", &["staging"]),
            ("آخرین تغییرات staging را بیاور", &["staging"]),
            ("test رو اجرا کن", &[]),
            ("continue fix/currency-rate", &["fix/currency-rate"]),
        ] {
            let found = found(text, Some("id-billing-api"));
            assert_eq!(named(&found), branches, "{text}");
            assert!(found.branches[0].is_here, "{text}");
        }
    }

    #[test]
    fn a_document_is_wanted_only_when_somebody_asks_to_write_one() {
        for text in [
            "test it and create a document for it",
            "Write a short doc about the login",
            "please update the docs",
            "document this",
            "Explain the export and write it down",
            "یک مستند برای این تغییر بنویس",
            "داکیومنتش رو هم درست کن",
            "برای این یه سند بساز",
        ] {
            assert!(found(text, None).document.is_some(), "{text}");
        }
        for text in [
            "Fix the document upload",
            "Add a document table",
            "Read the documentation and tell me what it says",
            "Fix the total, but don't write a document",
            "The server goes down",
            "Tell me how the documents are stored",
            "این تغییر را بده ولی مستند ننویس",
            "جمع را درست کن",
        ] {
            assert_eq!(found(text, None).document, None, "{text}");
        }
    }

    #[test]
    fn an_item_of_the_library_is_used_when_it_is_named() {
        let uses = |text: &str| {
            let uses = found(text, None).uses.into_iter();
            uses.map(|u| u.name).collect::<Vec<_>>()
        };
        assert_eq!(uses("/release-notes for this branch"), ["release-notes"]);
        assert_eq!(uses("Look at it with reviewer"), ["reviewer"]);
        assert_eq!(uses("Let the reviewer agent look"), ["reviewer"]);
        assert!(uses("The reviewer of the pull request was not happy").is_empty());
    }

    #[test]
    fn a_message_without_words_or_links_finds_only_the_project() {
        let all = projects(&["web-app"]);
        let project = project_of("", &all, None).unwrap();
        let found = detect("", project.clone(), &all, &[], (&[], None), &[]);
        let only = Related {
            project: Some(project),
            ..Related::default()
        };
        assert_eq!(found, only);
    }
}
