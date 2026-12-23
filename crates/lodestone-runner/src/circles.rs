//! Notices a session that goes in circles: the same error comes back again and again.

use std::collections::HashMap;

use serde_json::Value;

use crate::telling::{failure_counts, start_of, telling_line, TellingLine};

/// An error that came back too often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeated {
    /// The line that tells what went wrong, as it was written. Empty when it had none.
    pub error: String,
    /// How often it came.
    pub count: u32,
    /// The tool call that failed with it first.
    pub first_call: String,
}

/// A use of a tool, as far as it says whether the same is tried again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolUsed {
    /// The call that started the subagent that used it. `None` for the session itself.
    pub by: Option<String>,
    /// The tool.
    pub tool: String,
    /// What it worked on: the file, the command, or all that it was given.
    given: String,
    /// The program that a command runs and what that does, such as `npm test`. Empty for other tools.
    program: String,
}

impl ToolUsed {
    /// The use of a tool with this input.
    pub fn new(by: Option<&str>, tool: &str, input: &Value) -> Self {
        let text = |key: &str| input.get(key).and_then(Value::as_str);
        let file = text("file_path").or_else(|| text("notebook_path"));
        let command =
            || text("command").map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "));
        let command = command();
        let program = command.as_deref().map(program_of).unwrap_or_default();
        let given = file.map(str::to_owned).or(command);
        Self {
            by: by.map(str::to_owned),
            tool: tool.to_owned(),
            given: given.unwrap_or_else(|| input.to_string()),
            program,
        }
    }
}

/// The first two words of what a command does: `npm test` in `cd web && CI=1 npm test -- --run`.
fn program_of(command: &str) -> String {
    let mut rest = command;
    while let Some((_, after)) = rest.split_once("&& ").filter(|_| rest.starts_with("cd ")) {
        rest = after;
    }
    let words = rest.split(' ').skip_while(|w| w.contains('='));
    words.take(2).collect::<Vec<_>>().join(" ")
}

/// An error, by whom and with which tool. Two that are equal are the same for people too.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Kind {
    by: Option<String>,
    tool: String,
    /// The telling line, without what differs from one time to the next.
    line: String,
    /// How many tests failed or errors there were. Another number is progress.
    counts: Vec<String>,
}

/// A tool call that failed.
#[derive(Debug, Clone)]
struct Failure {
    call: String,
    given: String,
    program: String,
}

/// Detects a run stuck repeating the same tool error. The session itself and each of its subagents
/// count for themselves. What was put right does not count any more.
#[derive(Debug, Clone)]
pub struct LoopDetector {
    threshold: u32,
    /// The failures that nothing put right yet: of the same command or for the same file.
    same: HashMap<(Kind, String), Vec<String>>,
    /// The same, whatever the tool was given.
    any: HashMap<Kind, Vec<Failure>>,
}

impl LoopDetector {
    /// A detector that trips when the same error comes `threshold` times from the same command or
    /// for the same file, or twice as often from others: a command that is only worded differently
    /// must not hide a circle for ever.
    pub fn new(threshold: u32) -> Self {
        Self {
            threshold: threshold.max(1),
            same: HashMap::new(),
            any: HashMap::new(),
        }
    }

    /// Records the error of a tool call. Returns it when it came too often.
    pub fn record_error(&mut self, call: &str, used: &ToolUsed, error: &str) -> Option<Repeated> {
        let TellingLine { line, says_what } = telling_line(error);
        let kind = Kind {
            by: used.by.clone(),
            tool: used.tool.clone(),
            line: normalize_error(&line),
            counts: failure_counts(error),
        };
        let repeated = |calls: Vec<&String>, most: u32| {
            let count = u32::try_from(calls.len()).unwrap_or(u32::MAX);
            (count >= most).then(|| Repeated {
                error: start_of(&line),
                count,
                first_call: calls[0].clone(),
            })
        };
        let key = (kind.clone(), used.given.clone());
        let same = self.same.entry(key).or_default();
        same.push(call.to_owned());
        let same = repeated(same.iter().collect(), self.threshold);
        if !says_what {
            // Only an exit code: two commands have nothing in common then.
            return same;
        }
        let any = self.any.entry(kind).or_default();
        any.push(Failure {
            call: call.to_owned(),
            given: used.given.clone(),
            program: used.program.clone(),
        });
        let any = any.iter().map(|f| &f.call).collect();
        same.or_else(|| repeated(any, self.threshold * 2))
    }

    /// Records that a tool did its work. The same command, or the same file, starts from nothing
    /// then. Failures with other words or for other files are over when the same program worked, or
    /// the same tool for a file: `ls` says nothing about a test that fails.
    pub fn record_success(&mut self, used: &ToolUsed) {
        let is_same = |kind: &Kind| kind.by == used.by && kind.tool == used.tool;
        self.same
            .retain(|(kind, given), _| !(is_same(kind) && *given == used.given));
        for (_, failures) in self.any.iter_mut().filter(|(kind, _)| is_same(kind)) {
            failures.retain(|f| f.given != used.given && f.program != used.program);
        }
    }
}

/// Normalizes an error message so cosmetic differences (numbers, line and
/// column positions, timings, whitespace, case) don't hide a repeat.
pub fn normalize_error(content: &str) -> String {
    let mut out = String::with_capacity(content.len().min(300));
    let mut last_was_digit = false;
    let mut last_was_space = false;
    for c in content.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_digit() {
            if !last_was_digit {
                out.push('#');
            }
            last_was_digit = true;
            last_was_space = false;
            continue;
        }
        if c == '.' && last_was_digit {
            // "0.31" → "#": the decimal point belongs to the number.
            continue;
        }
        last_was_digit = false;
        if c.is_whitespace() {
            if !last_was_space && !out.is_empty() {
                out.push(' ');
            }
            last_was_space = true;
            continue;
        }
        last_was_space = false;
        out.push(c);
        if out.len() >= 300 {
            break;
        }
    }
    out.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalization_hides_numbers_and_spacing() {
        assert_eq!(
            normalize_error("Error: test failed at src/lib.rs:12:5 (took 0.31s)"),
            normalize_error("error:  test failed at src/lib.rs:14:9 (took 0.27s)\n")
        );
        assert_ne!(
            normalize_error("file not found"),
            normalize_error("permission denied")
        );
    }

    /// What the detector says to each error, one call after the other, named by their numbers.
    fn said(errors: &[(ToolUsed, &str)]) -> Vec<Option<(u32, String)>> {
        let mut detector = LoopDetector::new(3);
        let calls = errors.iter().enumerate();
        calls
            .map(|(n, (used, error))| {
                let repeated = detector.record_error(&n.to_string(), used, error)?;
                Some((repeated.count, repeated.first_call))
            })
            .collect()
    }

    fn runs(command: &str) -> ToolUsed {
        ToolUsed::new(None, "Bash", &json!({ "command": command }))
    }

    fn reads(path: &str) -> ToolUsed {
        ToolUsed::new(None, "Read", &json!({ "file_path": path }))
    }

    /// The same three, with nothing said.
    fn is_quiet(errors: &[(ToolUsed, &str)]) {
        let said = said(errors);
        assert!(said.iter().all(Option::is_none), "{said:?}");
    }

    #[test]
    fn editing_and_failing_with_the_same_command_is_a_circle() {
        let error = |n: u32| format!("Exit code 1\nTypeError: rate is null at rate.ts:{n}");
        let (one, two, three) = (error(12), error(14), error(9));
        let other = (runs("ls src"), "Exit code 2\nls: cannot access 'src'");
        let said = said(&[
            other,
            (runs("npm  test"), &one),
            (runs("npm test"), &two),
            (runs("npm test\n"), &three),
        ]);
        assert_eq!(said, [None, None, None, Some((3, "1".into()))]);
    }

    #[test]
    fn a_command_that_is_only_worded_differently_is_a_circle_after_twice_as_many() {
        let commands: Vec<_> = (0..6)
            .map(|n| runs(&format!("npm test -- --run {n}")))
            .collect();
        let error = "TypeError: rate is null";
        let errors: Vec<_> = commands.into_iter().map(|c| (c, error)).collect();
        let said = said(&errors);
        assert!(said[..5].iter().all(Option::is_none), "{said:?}");
        assert_eq!(said[5], Some((6, "0".into())));
    }

    /// What the detector says to each call of a story, by its number. `None` is a call that worked.
    fn story(calls: &[(ToolUsed, Option<&str>)]) -> Vec<(usize, u32, String)> {
        let mut detector = LoopDetector::new(3);
        let mut said = Vec::new();
        for (n, (used, error)) in calls.iter().enumerate() {
            match error {
                None => detector.record_success(used),
                Some(error) => {
                    let repeated = detector.record_error(&n.to_string(), used, error);
                    said.extend(repeated.map(|r| (n, r.count, r.first_call)));
                }
            }
        }
        said
    }

    #[test]
    fn what_worked_in_between_ends_the_count_of_the_same_command_only() {
        let error = Some("TypeError: rate is null");
        let edit = || {
            let input = json!({"file_path": "src/rate.ts"});
            (ToolUsed::new(None, "Edit", &input), None)
        };
        let fails = || (runs("npm test"), error);
        // Edits and a look around put nothing right.
        let circle = [
            fails(),
            edit(),
            (runs("ls"), None),
            fails(),
            edit(),
            fails(),
        ];
        assert_eq!(story(&circle), [(5, 3, "0".into())]);
        // The test passed once, so it counts from there.
        let passes = || (runs("npm test"), None);
        let twice = [fails(), fails(), passes(), fails(), fails()];
        assert!(story(&twice).is_empty());
        let again = [fails(), fails(), passes(), fails(), fails(), fails()];
        assert_eq!(story(&again), [(5, 3, "3".into())]);
    }

    #[test]
    fn six_other_commands_are_a_circle_until_one_of_that_program_works() {
        let error = Some("TypeError: rate is null");
        let test = |n: usize| runs(&format!("cd web && CI=1 npm test -- --run {n}"));
        let mut calls = Vec::new();
        for n in 0..6 {
            calls.push((test(n), error));
            // None of these says that the test works now.
            calls.push((runs("ls"), None));
            calls.push((runs("cd web && npm run build"), None));
        }
        assert_eq!(story(&calls), [(15, 6, "0".into())]);
        calls[7] = (runs("npm test -- src/money"), None);
        assert!(story(&calls).is_empty());
    }

    #[test]
    fn missing_files_are_over_when_a_file_is_found() {
        let error = Some("File does not exist.");
        let mut calls: Vec<_> = (0..6).map(|n| (reads(&n.to_string()), error)).collect();
        assert_eq!(story(&calls), [(5, 6, "0".into())]);
        calls.insert(4, (reads("there"), None));
        assert!(story(&calls).is_empty());
    }

    #[test]
    fn what_a_subagent_does_right_is_not_the_work_of_the_session() {
        let error = Some("TypeError: rate is null");
        let input = json!({"command": "npm test"});
        let sub = || (ToolUsed::new(Some("x"), "Bash", &input), None);
        let own = || (runs("npm test"), error);
        assert_eq!(story(&[own(), sub(), own(), sub(), own()]).len(), 1);
    }

    #[test]
    fn a_program_is_found_behind_what_comes_before_it() {
        for (command, program) in [
            ("npm test", "npm test"),
            ("cd web && CI=1 npm test -- --run", "npm test"),
            ("cd a && cd b && ls", "ls"),
            ("make", "make"),
            ("", ""),
        ] {
            assert_eq!(program_of(command), program);
        }
    }

    #[test]
    fn three_files_that_are_missing_are_no_circle_but_one_is() {
        let error = "File does not exist. Note: your current working directory is /work/project.";
        is_quiet(&[
            (reads("a"), error),
            (reads("b"), error),
            (reads("c"), error),
        ]);
        let said = said(&[
            (reads("a"), error),
            (reads("a"), error),
            (reads("a"), error),
        ]);
        assert_eq!(said[2], Some((3, "0".into())));
    }

    #[test]
    fn an_exit_code_alone_counts_only_for_the_same_command() {
        let commands: Vec<_> = (0..9).map(|n| runs(&format!("grep {n} a"))).collect();
        let errors: Vec<_> = commands.into_iter().map(|c| (c, "Exit code 1")).collect();
        is_quiet(&errors);
        let same = || (runs("grep x a"), "Exit code 1");
        assert_eq!(said(&[same(), same(), same()])[2], Some((3, "0".into())));
    }

    #[test]
    fn other_failures_after_the_same_beginning_are_no_circle() {
        let begin = " ✓ src/money.test.ts (12 tests) 31ms\n".repeat(20);
        let fails = [
            "TypeError: rate is null",
            "AssertionError: 3 is not 4",
            "ReferenceError: eur",
        ];
        let errors = fails.map(|e| format!("Exit code 1\n{begin}{e}"));
        is_quiet(&errors.each_ref().map(|e| (runs("npm test"), e.as_str())));
    }

    #[test]
    fn fewer_failures_are_progress() {
        let test = || runs("cargo test");
        // In the line that tells what went wrong, and in a line after it.
        for error in [
            |n: u32| format!("Exit code 101\nerror: test failed: {n} of 12 failed"),
            |n: u32| {
                format!("test rate::eur ... FAILED\ntest result: FAILED. 3 passed; {n} failed")
            },
        ] {
            let [a, b, c] = [9, 5, 1].map(error);
            is_quiet(&[(test(), &a), (test(), &b), (test(), &c)]);
            assert!(said(&[(test(), &a), (test(), &a), (test(), &a)])[2].is_some());
        }
    }

    #[test]
    fn subagents_count_for_themselves() {
        let error = "File has not been read yet. Read it first before writing to it.";
        let by = |who: &str| {
            let input = json!({"file_path": "src/rate.ts"});
            (ToolUsed::new(Some(who), "Edit", &input), error)
        };
        is_quiet(&[by("x"), by("y"), by("z"), by("x"), by("y"), by("z")]);
        let said = said(&[by("x"), by("y"), by("y"), by("y")]);
        assert_eq!(said[3], Some((3, "1".into())));
    }

    #[test]
    fn another_tool_is_another_error() {
        let input = json!({"file_path": "a"});
        let with = |tool| (ToolUsed::new(None, tool, &input), "nope");
        is_quiet(&[with("Read"), with("Edit"), with("Write")]);
    }

    #[test]
    fn a_long_line_is_compared_whole_and_shown_short() {
        let long = |end: &str| format!("error: {} {end}", "no rate ".repeat(28));
        let (a, b) = (long("EUR"), long("USD"));
        is_quiet(&[
            (runs("x"), &a),
            (runs("x"), &a),
            (runs("x"), &b),
            (runs("x"), &b),
        ]);
        let mut detector = LoopDetector::new(1);
        let shown = detector.record_error("a", &runs("x"), &a).unwrap().error;
        assert!(
            shown.ends_with("rate…") || shown.ends_with("no…"),
            "{shown}"
        );
    }
}
