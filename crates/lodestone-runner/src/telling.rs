//! The line of an error that tells people what went wrong.

/// Most characters of it.
const MAX_LINE: usize = 200;

/// What people are told of an error.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TellingLine {
    /// The whole line, see [`start_of`]. Empty when the error has no words.
    pub line: String,
    /// It says more than that something failed.
    pub says_what: bool,
}

/// The first line that names a failure, or else the first with words in it. A command that failed
/// starts with its exit code, and often says a lot before it fails.
pub(crate) fn telling_line(error: &str) -> TellingLine {
    let plain = without_colours(error)
        .replace("<tool_use_error>", "")
        .replace("</tool_use_error>", "");
    let lines = || plain.lines().map(str::trim).filter(|l| has_words(l));
    let telling = || lines().filter(|l| !l.starts_with("Exit code "));
    let line = telling()
        .find(|l| names_failure(l))
        .or_else(|| telling().next());
    TellingLine {
        says_what: line.is_some(),
        line: line.or_else(|| lines().next()).unwrap_or_default().into(),
    }
}

/// The numbers that say how many failed, such as in "9 of 12 failed", "3 previous errors" or
/// "Failures: 2".
pub(crate) fn failure_counts(error: &str) -> Vec<String> {
    let plain = without_colours(error);
    plain.lines().flat_map(counts_of_line).collect()
}

fn counts_of_line(line: &str) -> Vec<String> {
    let words = words_of(line);
    let is_number = |w: &str| w.bytes().all(|b| b.is_ascii_digit());
    let is_count = |at: usize| {
        let label = at
            .checked_sub(1)
            .map(|before| words[before].1.to_lowercase());
        let labelled = label.is_some_and(|label| match words[at].0.trim() {
            ":" | "=" => COUNTED.contains(&label.as_str()) && label != "error",
            "" => label == "fail",
            _ => false,
        });
        // What it counts comes after it, and nothing but words between: in "12: error" it is a line.
        let mut after = words[at + 1..]
            .iter()
            .take_while(|(gap, _)| matches!(gap.trim(), "" | "/"));
        let what =
            after.find(|(_, w)| !is_number(w) && !BETWEEN.contains(&w.to_lowercase().as_str()));
        labelled || what.is_some_and(|(_, w)| COUNTED.contains(&w.to_lowercase().as_str()))
    };
    let numbers = (0..words.len()).filter(|&at| is_number(words[at].1) && is_count(at));
    numbers.map(|at| words[at].1.to_owned()).collect()
}

/// What is counted.
const COUNTED: [&str; 7] = [
    "fail", "failed", "failing", "failure", "failures", "error", "errors",
];
/// Words between a number and what it counts.
const BETWEEN: [&str; 7] = ["of", "out", "the", "test", "tests", "previous", "files"];

/// The words of a line, each with what stands before it.
fn words_of(line: &str) -> Vec<(&str, &str)> {
    let mut words = Vec::new();
    let mut rest = line;
    while let Some(begin) = rest.find(char::is_alphanumeric) {
        let (gap, from) = rest.split_at(begin);
        let end = from.find(|c: char| !c.is_alphanumeric());
        let (word, after) = from.split_at(end.unwrap_or(from.len()));
        words.push((gap, word));
        rest = after;
    }
    words
}

fn has_words(line: &str) -> bool {
    line.contains(char::is_alphabetic)
}

fn names_failure(line: &str) -> bool {
    let mut before = "";
    line.split(|c: char| !c.is_alphanumeric()).any(|word| {
        // "0 failed" and "no error" are good news.
        let none = matches!(before, "0" | "no" | "No");
        before = word;
        !none && is_failure(word)
    }) || line.contains("not found")
        || line.contains("No such file")
}

fn is_failure(word: &str) -> bool {
    // `TypeError`, but not the package `thiserror`.
    word.ends_with("Error")
        || word.ends_with("Exception")
        || matches!(
            word.to_lowercase().as_str(),
            "error"
                | "err"
                | "fail"
                | "failed"
                | "failure"
                | "fatal"
                | "panicked"
                | "cannot"
                | "denied"
        )
}

/// The start of a line, cut between two words: half a password is not recognized as one when secrets are hidden.
pub(crate) fn start_of(line: &str) -> String {
    let Some((end, _)) = line.char_indices().nth(MAX_LINE) else {
        return line.to_owned();
    };
    let whole = line[..end].rfind(char::is_whitespace);
    whole.map_or_else(String::new, |at| format!("{}…", line[..at].trim_end()))
}

/// The text without what colours it in a terminal.
fn without_colours(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut parts = text.split("\u{1b}[");
    plain.push_str(parts.next().unwrap_or_default());
    for part in parts {
        // A sequence ends with its first letter.
        let end = part.find(|c: char| c.is_ascii_alphabetic());
        plain.push_str(end.map_or("", |at| &part[at + 1..]));
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_that_names_the_failure_is_found() {
        for (error, line) in [
            ("File does not exist.", "File does not exist."),
            (
                "<tool_use_error>File has not been read yet.</tool_use_error>",
                "File has not been read yet.",
            ),
            (
                "Exit code 101\n   Compiling thiserror v2.0.1\nerror[E0308]: mismatched types\n --> a.rs",
                "error[E0308]: mismatched types",
            ),
            (
                "Exit code 1\n\n> billing-api@1.0.0 test\n> vitest run\n\n\u{1b}[31mTypeError\u{1b}[39m: rate is null",
                "TypeError: rate is null",
            ),
            (
                "Exit code 1\n==== 0 failed so far ====\nFAILED tests/test_rate.py::test_eur",
                "FAILED tests/test_rate.py::test_eur",
            ),
            ("Exit code 2\n=====\nusage: rate [-h]", "usage: rate [-h]"),
            ("Exit code 1", "Exit code 1"),
            ("", ""),
        ] {
            let told = telling_line(error);
            assert_eq!(told.line, line);
            assert_eq!(told.says_what, !matches!(line, "" | "Exit code 1"));
        }
    }

    #[test]
    fn a_long_line_is_cut_between_two_words() {
        let line = start_of(&format!(
            "error: {} DB_PASSWORD={}",
            "é ".repeat(90),
            "x".repeat(60)
        ));
        assert!(line.ends_with("é…"), "{line}");
        assert!(line.chars().count() <= MAX_LINE);
        assert_eq!(start_of(&"x".repeat(900)), "");
    }

    #[test]
    fn numbers_that_count_failures_are_found_and_others_are_not() {
        for (line, counts) in [
            ("5 failed, 7 passed in 0.31s", &["5"][..]),
            ("9 of 12 failed", &["9", "12"]),
            ("9/12 tests failed", &["9", "12"]),
            ("Found 3 errors in 2 files.", &["3"]),
            ("could not compile due to 2 previous errors", &["2"]),
            ("Tests run: 5, Failures: 2, Errors: 0", &["2", "0"]),
            ("# fail 3", &["3"]),
            ("12 tests completed, 3 failed", &["3"]),
            ("\u{1b}[31m4 failed\u{1b}[39m", &["4"]),
            ("src/lib.rs:12:5: error: no rate", &[]),
            ("src/rate.ts(12,5): error TS2345: no", &[]),
            ("error: 12 is no rate", &[]),
            ("test failed at src/lib.rs:12:5 (took 0.31s)", &[]),
        ] {
            assert_eq!(failure_counts(line), counts, "{line}");
        }
    }
}
