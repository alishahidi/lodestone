//! What Claude Code says about the user's own code: other lines for some that they chose, and notes on a change.

use serde::{Deserialize, Serialize};

/// Most characters of lines that take the place of others.
const MAX_LINES: usize = 60_000;
/// Most notes on one change.
const MOST_NOTES: usize = 30;

/// Lines that take the place of those that the user chose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LinesAnswer {
    /// The whole new text for the chosen lines, with their spaces at the start. Empty when they go away.
    pub text: String,
    /// One short sentence: what is different, or why nothing can be changed here.
    pub why: String,
}

/// What is wrong with such an answer. Empty when it can be used.
pub fn check_lines(answer: &LinesAnswer) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.text.chars().count() > MAX_LINES {
        problems.push(format!("`text` is longer than {MAX_LINES} characters."));
    }
    if answer.text.trim_start().starts_with("```") {
        problems.push("`text` is only the lines themselves, without ``` around them.".to_owned());
    }
    if answer.why.trim().is_empty() {
        problems.push("`why` is empty.".to_owned());
    }
    problems
}

/// A note at a line of the user's change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CodeNote {
    /// The file, as the change names it.
    pub file: String,
    /// The line in the file as it is now, from 1.
    pub line: u32,
    /// What is wrong there and what follows from it, in one to three short sentences.
    pub words: String,
    /// True for what breaks something, loses data or opens a door.
    pub is_serious: bool,
}

/// What was found in a change that is not committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NotesAnswer {
    /// One or two sentences: what was looked at, and the most important.
    pub text: String,
    /// The notes, the worst first. Empty when nothing was found.
    pub notes: Vec<CodeNote>,
}

/// What is wrong with such notes. `files` are the paths of the change and how many lines each has now.
pub fn check_notes(answer: &NotesAnswer, files: &[(String, u32)]) -> Vec<String> {
    let mut problems = Vec::new();
    if answer.text.trim().is_empty() {
        problems.push("`text` is empty.".to_owned());
    }
    if answer.notes.len() > MOST_NOTES {
        problems.push(format!("There are more than {MOST_NOTES} notes."));
    }
    for note in &answer.notes {
        if note.words.trim().is_empty() {
            problems.push(format!("The note on {} has no words.", note.file));
        }
        match files.iter().find(|(path, _)| *path == note.file) {
            None => problems.push(format!("The change has no file \"{}\".", note.file)),
            Some((_, lines)) if note.line == 0 || note.line > (*lines).max(1) => {
                problems.push(format!("{} has no line {}.", note.file, note.line));
            }
            Some(_) => {}
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_stands_at_a_line_that_is_there() {
        let files = [("a.rs".to_owned(), 3)];
        let answer = |file: &str, line| NotesAnswer {
            text: "One thing.".into(),
            notes: vec![CodeNote {
                file: file.into(),
                line,
                words: "It divides by zero.".into(),
                is_serious: true,
            }],
        };
        assert!(check_notes(&answer("a.rs", 3), &files).is_empty());
        assert_eq!(check_notes(&answer("a.rs", 4), &files).len(), 1);
        assert_eq!(check_notes(&answer("a.rs", 0), &files).len(), 1);
        assert_eq!(check_notes(&answer("b.rs", 1), &files).len(), 1);
    }

    #[test]
    fn new_lines_are_only_the_lines() {
        let answer = |text: &str| LinesAnswer {
            text: text.into(),
            why: "It counts.".into(),
        };
        assert!(check_lines(&answer("")).is_empty());
        assert!(check_lines(&answer("  return 0;")).is_empty());
        assert_eq!(check_lines(&answer("```\nreturn 0;\n```")).len(), 1);
    }
}
