//! Research: a task that finds something out instead of changing code. Its result is a document that later tasks are told.

use serde::{Deserialize, Serialize};

use crate::entities::{Id, Task, Timestamp};
use crate::library::tag;
use crate::text::{one_line, visible};
use crate::TaskWay;

/// The tag of a task that finds something out and changes nothing.
pub const RESEARCH_TAG: &str = "research";

/// The tag of a task whose work people see on a screen.
pub const UI_TAG: &str = "ui";

/// Most characters of a result. What is longer is a book, and no task could be told it.
pub const MAX_RESULT: usize = 24_000;

/// Most characters of a summary.
pub const MAX_SUMMARY: usize = 600;

/// Most characters of a title, and of what a source is about.
const MAX_ABOUT: usize = 200;

/// Most characters of an address.
const MAX_ADDRESS: usize = 2_000;

/// The answer to a request that changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ReplyAnswer {
    /// The answer as Markdown, in the language of the request. At most 24,000 characters.
    pub text: String,
    /// The same in one sentence.
    pub summary: String,
}

/// What is wrong with such an answer. Empty when it can be used.
pub fn check_reply(answer: &ReplyAnswer) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.text.trim().is_empty() {
        problems.push("The answer is empty.".to_owned());
    }
    if answer.text.chars().count() > MAX_RESULT {
        problems.push(format!(
            "The answer is longer than {MAX_RESULT} characters."
        ));
    }
    if answer.summary.trim().is_empty() || answer.summary.chars().count() > MAX_SUMMARY {
        problems.push(format!("The summary needs 1 to {MAX_SUMMARY} characters."));
    }
    problems
}

/// What a research run found out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ResearchAnswer {
    /// The result as Markdown, without a title and without a list of sources. It begins with the answer. At most 24,000
    /// characters.
    pub text: String,
    /// What later tasks must know, in at most 5 short lines of plain text and 600 characters.
    pub summary: String,
    /// Everything the result rests on: whole addresses of pages that were opened, and files of the project.
    pub sources: Vec<Source>,
}

/// Something that a result rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// The whole address of a page, such as `https://www.example.com/docs`, or a file of the project, such as `src/rates.py`.
    pub place: String,
    /// What it says, in a few words.
    pub about: String,
}

impl Source {
    /// True for a page, false for a file of the project.
    pub fn is_page(&self) -> bool {
        self.place.starts_with("https://") || self.place.starts_with("http://")
    }
}

/// The result of a research task, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchNote {
    /// The task that asked for it.
    pub task_id: Id,
    /// The run that found it out.
    pub run_id: Id,
    /// The whole document, as Markdown.
    pub text: String,
    /// What later tasks must know.
    pub summary: String,
    /// What the run opened and searched for, one line each.
    pub looked_at: String,
    /// Whether it still has to be reviewed, or to become a document. Not after it was refused.
    pub waits: bool,
    /// When it was found out.
    pub created_at: Timestamp,
}

impl Task {
    /// Whether it finds something out instead of changing files.
    pub fn is_research(&self) -> bool {
        self.is_answer() || has_tag(&self.tags, RESEARCH_TAG)
    }

    /// Whether it only answers the user: no review, and no document of the project.
    pub fn is_answer(&self) -> bool {
        self.way == TaskWay::Answer
    }

    /// Whether people see its work on a screen.
    pub fn is_ui(&self) -> bool {
        has_tag(&self.tags, UI_TAG)
    }
}

/// Whether a tag is among those of a task, however it is written.
pub fn has_tag(tags: &[String], wanted: &str) -> bool {
    tags.iter().any(|t| tag(t) == wanted)
}

/// The heading of the part that later tasks are always told.
const IN_SHORT: &str = "## In short";

/// The document that a result becomes. `opened` are the pages that the session opened: the others say that it did not.
pub fn document(title: &str, answer: &ResearchAnswer, opened: &[String]) -> String {
    let is_opened = |place: &str| opened.iter().any(|o| same_page(o, place));
    let sources = answer.sources.iter().map(|s| {
        let place = one_line(&s.place, MAX_ADDRESS);
        let note = if s.is_page() && !is_opened(&place) {
            " (not opened, only found by a search or known)"
        } else {
            ""
        };
        format!("- {place}: {}{note}", one_line(&s.about, MAX_ABOUT))
    });
    // What nobody sees in it could still speak to a later session.
    visible(&format!(
        "# {}\n\n{IN_SHORT}\n\n{}\n\n## Result\n\n{}\n\n## Sources\n\n{}\n",
        title.trim(),
        answer.summary.trim(),
        answer.text.trim(),
        sources.collect::<Vec<_>>().join("\n")
    ))
}

/// Whether two addresses are one page: a part of a page, and a slash at the end, make no difference.
fn same_page(one: &str, other: &str) -> bool {
    let page = |address: &str| {
        let whole = address.trim().split('#').next().unwrap_or_default();
        let bare = whole
            .trim_start_matches("https://")
            .trim_start_matches("http://");
        bare.trim_end_matches('/').to_owned()
    };
    page(one) == page(other)
}

/// The title of a document of research, and what it says in short. A person can have written it anew, so both are taken
/// from its text as it is now.
pub fn in_short(text: &str) -> (String, String) {
    let text = text.replace("\r\n", "\n");
    let title = text.lines().find_map(|l| l.strip_prefix("# "));
    let title = one_line(title.unwrap_or("Research"), MAX_ABOUT);
    let after = text
        .split_once(&format!("{IN_SHORT}\n"))
        .map(|(_, after)| after);
    let own = after.map(|after| {
        let lines = after.lines().take_while(|l| !l.starts_with('#'));
        lines.collect::<Vec<_>>().join("\n").trim().to_owned()
    });
    let plain = || {
        let lines = text.lines().filter(|l| !l.starts_with('#'));
        lines.collect::<Vec<_>>().join(" ")
    };
    let short = own.filter(|o| !o.is_empty()).unwrap_or_else(plain);
    (title, one_line(&short, MAX_SUMMARY))
}

/// Checks that a result can be used as a document.
pub fn check_research(answer: &ResearchAnswer) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.text.trim().is_empty() {
        problems.push("The result has no text.".to_owned());
    }
    if answer.summary.trim().is_empty() {
        problems.push("The result has no summary.".to_owned());
    }
    let mut limit = |name: &str, text: &str, most: usize| {
        let count = text.chars().count();
        if count > most {
            problems.push(format!(
                "The {name} has {count} characters; it can have at most {most}."
            ));
        }
    };
    limit("text", &answer.text, MAX_RESULT);
    limit("summary", &answer.summary, MAX_SUMMARY);
    if answer.sources.is_empty() {
        problems.push(
            "The result names no source. Name the pages and the files that it rests on.".to_owned(),
        );
    }
    for source in &answer.sources {
        let place = source.place.trim();
        if place.is_empty() || place.contains(char::is_whitespace) && source.is_page() {
            problems.push(format!("The source \"{place}\" is no address and no file."));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer() -> ResearchAnswer {
        ResearchAnswer {
            text: "Use the daily rates.".into(),
            summary: "Daily rates are enough.".into(),
            sources: vec![Source {
                place: "https://rates.example.com/docs".into(),
                about: "how often they change".into(),
            }],
        }
    }

    #[test]
    fn a_tag_counts_however_it_is_written() {
        let has = |tag: &str| has_tag(&["db".into(), tag.into()], RESEARCH_TAG);
        assert!(has("research") && has("#Research ") && has("RESEARCH"));
        assert!(!has("researcher") && !has("re search"));
    }

    #[test]
    fn a_result_has_a_text_a_summary_and_sources() {
        assert_eq!(check_research(&answer()), [""; 0]);
        type Change = fn(&mut ResearchAnswer);
        let broken: [(Change, &str); 6] = [
            (|a| a.text = " \n".into(), "no text"),
            (|a| a.summary.clear(), "no summary"),
            (|a| a.text = "x".repeat(MAX_RESULT + 1), "at most 24000"),
            (|a| a.summary = "x".repeat(MAX_SUMMARY + 1), "at most 600"),
            (|a| a.sources.clear(), "no source"),
            (|a| a.sources[0].place = " ".into(), "no address"),
        ];
        for (change, expected) in broken {
            let mut a = answer();
            change(&mut a);
            let problems = check_research(&a);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].contains(expected), "{problems:?}");
        }
    }

    #[test]
    fn a_document_says_which_pages_nobody_opened() {
        let mut a = answer();
        for place in ["https://other.example.com/x", "src/rates.py"] {
            let about = "more\nof it".into();
            let place = place.into();
            a.sources.push(Source { place, about });
        }
        let opened = ["http://rates.example.com/docs/#prices".to_owned()];
        let text = document("Compare rates", &a, &opened);
        assert_eq!(
            text,
            "# Compare rates\n\n## In short\n\nDaily rates are enough.\n\n## Result\n\nUse the daily rates.\n\n## Sources\n\n\
             - https://rates.example.com/docs: how often they change\n\
             - https://other.example.com/x: more of it (not opened, only found by a search or known)\n\
             - src/rates.py: more of it\n"
        );
    }

    #[test]
    fn what_it_says_in_short_follows_the_text() {
        let short = |text: &str| in_short(text);
        let is = |title: &str, words: &str| (title.to_owned(), words.to_owned());
        let text = document("Compare rates", &answer(), &[]);
        assert_eq!(short(&text), is("Compare rates", "Daily rates are enough."));
        let edited =
            "# Rates\r\n\r\n## In short\r\n\r\nUse hourly\r\nrates.\r\n\r\n## Why\r\n\r\nLong.";
        assert_eq!(short(edited), is("Rates", "Use hourly rates."));
        assert_eq!(short("Only words."), is("Research", "Only words."));
        assert_eq!(short(""), is("Research", ""));
    }
}
