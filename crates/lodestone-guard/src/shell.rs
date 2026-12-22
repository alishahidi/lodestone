//! Reads a shell command well enough to know which programs it starts and which files it writes.
//!
//! It is no shell: what only exists when the command runs, such as the value of a variable, stays
//! unknown.

/// How deep commands inside commands are read.
const MAX_DEPTH: usize = 6;

/// One program with its arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Call {
    /// The program and its arguments, without quotes.
    pub words: Vec<String>,
    /// The files that `>` and `>>` write to.
    pub writes: Vec<String>,
    /// It reads what the call before it prints.
    pub piped: bool,
}

/// Keywords that stand before a command.
const KEYWORDS: [&str; 11] = [
    "if", "then", "else", "elif", "do", "while", "until", "!", "{", "}", "time",
];

/// Shells that take a whole command as text.
pub(crate) const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];

/// The programs that a command starts, in order, also those inside `$(...)`, `sh -c`, `xargs` and
/// the like.
pub(crate) fn calls(command: &str) -> Vec<Call> {
    let mut all = Vec::new();
    read(command, 0, &mut all);
    all
}

fn read(command: &str, depth: usize, all: &mut Vec<Call>) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut reader = Reader::new(command);
    while let Some(call) = reader.next_call() {
        for inner in std::mem::take(&mut reader.inner) {
            read(&inner, depth + 1, all);
        }
        let words = unwrapped(&call.words);
        if let Some(script) = script_of(words) {
            read(&script, depth + 1, all);
        }
        for (at, word) in words.iter().enumerate() {
            let runs = matches!(word.as_str(), "-exec" | "-execdir" | "-ok");
            if runs && name(words) == "find" {
                let words = unwrapped(&words[at + 1..]).to_vec();
                all.push(Call {
                    words,
                    ..Call::default()
                });
            }
        }
        all.push(Call {
            words: words.to_vec(),
            ..call
        });
    }
}

/// The name of the program, without its folder.
pub(crate) fn name(words: &[String]) -> &str {
    let first = words.first().map_or("", String::as_str);
    first.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// The text that a shell or `eval` is told to run.
fn script_of(words: &[String]) -> Option<String> {
    let program = name(words);
    if program == "eval" {
        return Some(words[1..].join(" "));
    }
    if !SHELLS.contains(&program) {
        return None;
    }
    let is_c = |w: &String| w.starts_with('-') && !w.starts_with("--") && w.contains('c');
    let at = words.iter().position(is_c)?;
    words.get(at + 1).cloned()
}

/// The words from the program on that is really started: without `A=b`, `env`, `timeout 5` and
/// others that only start another one.
fn unwrapped(mut words: &[String]) -> &[String] {
    loop {
        let first = words.first().map_or("", String::as_str);
        // What these options take is a word of its own.
        let with_value: &[&str] = match name(words) {
            _ if KEYWORDS.contains(&first) || is_assignment(first) => {
                words = &words[1..];
                continue;
            }
            "env" => &["-u", "-C", "--unset", "--chdir"],
            "nice" => &["-n"],
            "timeout" => &["-k", "-s", "--kill-after", "--signal"],
            "xargs" => &["-I", "-n", "-P", "-L", "-d", "-a", "-s", "-E"],
            "stdbuf" => &["-i", "-o", "-e"],
            "command" | "exec" | "nohup" | "setsid" | "builtin" => &[],
            _ => return words,
        };
        let is_timeout = name(words) == "timeout";
        words = &words[1..];
        while let Some(word) = words.first().filter(|w| w.starts_with('-')) {
            let skip = 1 + usize::from(with_value.contains(&word.as_str()));
            words = &words[skip.min(words.len())..];
        }
        if is_timeout {
            words = words.get(1..).unwrap_or_default();
        }
    }
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Splits a command into calls and words.
struct Reader {
    chars: Vec<char>,
    at: usize,
    piped: bool,
    /// Commands inside the call that was read last.
    inner: Vec<String>,
    /// The ends of the texts (`<<END`) that begin after this line.
    texts: Vec<String>,
}

/// What a word is for.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Word,
    Write,
    /// Read from, or a number of an open file. Not of interest.
    Other,
    /// The end of a text that follows.
    End,
}

impl Reader {
    fn new(command: &str) -> Self {
        Self {
            chars: command.chars().collect(),
            at: 0,
            piped: false,
            inner: Vec::new(),
            texts: Vec::new(),
        }
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    /// Goes on when the next characters are these.
    fn eat(&mut self, text: &str) -> bool {
        let found = text
            .chars()
            .enumerate()
            .all(|(n, c)| self.peek(n) == Some(c));
        if found {
            self.at += text.chars().count();
        }
        found
    }

    /// The next call, or `None` at the end.
    fn next_call(&mut self) -> Option<Call> {
        let mut call = Call {
            piped: std::mem::take(&mut self.piped),
            ..Call::default()
        };
        let mut role = Role::Word;
        while let Some(c) = self.peek(0) {
            match c {
                ' ' | '\t' | '\r' => self.at += 1,
                '\\' if self.peek(1) == Some('\n') => self.at += 2,
                '#' => self.skip_line(),
                '\n' | ';' | '|' | '(' | ')' => {
                    self.at += 1;
                    let is_pipe = c == '|' && !self.eat("|");
                    if is_pipe {
                        self.eat("&");
                    }
                    if c == '\n' {
                        self.skip_texts();
                    }
                    self.piped = is_pipe;
                    if !is_empty(&call) {
                        return Some(call);
                    }
                    call.piped = is_pipe;
                }
                '&' if self.peek(1) != Some('>') => {
                    self.at += 1;
                    self.eat("&");
                    if !is_empty(&call) {
                        return Some(call);
                    }
                }
                '&' | '<' | '>' => role = self.redirect(),
                _ => {
                    let word = self.word();
                    // `2>` names an open file, not an argument.
                    let is_number = word.chars().all(|c| c.is_ascii_digit());
                    let is_open_file =
                        is_number && !word.is_empty() && matches!(self.peek(0), Some('<' | '>'));
                    match std::mem::replace(&mut role, Role::Word) {
                        Role::Word if is_open_file => {}
                        Role::Word => call.words.push(word),
                        Role::Write => call.writes.push(word),
                        Role::Other => {}
                        Role::End => self.texts.push(word),
                    }
                }
            }
        }
        (!is_empty(&call)).then_some(call)
    }

    /// Reads `>`, `<<` and the like, and says what the next word is.
    fn redirect(&mut self) -> Role {
        for (text, role) in [
            ("&>>", Role::Write),
            ("&>", Role::Write),
            ("<<<", Role::Other),
            ("<<-", Role::End),
            ("<<", Role::End),
            ("<&", Role::Other),
            (">&", Role::Other),
            (">>", Role::Write),
            (">|", Role::Write),
            (">", Role::Write),
        ] {
            if self.eat(text) {
                // `<(...)` and `>(...)` are read as commands in brackets.
                return if self.peek(0) == Some('(') {
                    Role::Word
                } else {
                    role
                };
            }
        }
        self.at += 1;
        if self.peek(0) == Some('(') {
            Role::Word
        } else {
            Role::Other
        }
    }

    fn skip_line(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.at += 1;
        }
    }

    /// Skips the texts whose ends were named on the line before. They are data, not commands.
    fn skip_texts(&mut self) {
        for end in std::mem::take(&mut self.texts) {
            while self.at < self.chars.len() {
                let start = self.at;
                self.skip_line();
                let line: String = self.chars[start..self.at].iter().collect();
                self.at += 1;
                if line.trim() == end {
                    break;
                }
            }
        }
    }

    /// One word, without its quotes.
    fn word(&mut self) -> String {
        let mut word = String::new();
        let mut quote: Option<char> = None;
        while let Some(c) = self.peek(0) {
            match (c, quote) {
                ('\'', None) => {
                    self.at += 1;
                    while let Some(c) = self.peek(0).filter(|c| *c != '\'') {
                        word.push(c);
                        self.at += 1;
                    }
                }
                ('"', None) => quote = Some('"'),
                ('"', Some(_)) => quote = None,
                ('\\', _) => {
                    self.at += 1;
                    match self.peek(0) {
                        Some('\n') | None => {}
                        Some(c) => {
                            // Between quotes it belongs to most characters.
                            if quote.is_some() && !matches!(c, '"' | '\\' | '$' | '`') {
                                word.push('\\');
                            }
                            word.push(c);
                        }
                    }
                }
                ('`', _) => {
                    let start = self.at + 1;
                    let rest = self.chars[start.min(self.chars.len())..].iter();
                    let inner: String = rest.take_while(|c| **c != '`').collect();
                    self.at = start + inner.chars().count();
                    self.inner.push(inner);
                    word.push('$');
                }
                ('$', _) if self.peek(1) == Some('(') => {
                    self.at += 2;
                    let inner = self.until_closed();
                    self.inner.push(inner);
                    word.push('$');
                    continue;
                }
                (' ' | '\t' | '\r' | '\n' | ';' | '|' | '&' | '(' | ')' | '<' | '>', None) => {
                    return word;
                }
                _ => word.push(c),
            }
            self.at += 1;
        }
        word
    }

    /// The text up to the bracket that closes the one before it.
    fn until_closed(&mut self) -> String {
        let start = self.at;
        let mut open = 1;
        while let Some(c) = self.peek(0) {
            match c {
                '\\' => self.at += 1,
                '\'' => {
                    self.at += 1;
                    while self.peek(0).is_some_and(|c| c != '\'') {
                        self.at += 1;
                    }
                }
                '(' => open += 1,
                ')' => open -= 1,
                _ => {}
            }
            self.at += 1;
            if open == 0 {
                return self.chars[start..self.at - 1].iter().collect();
            }
        }
        self.at = self.chars.len();
        self.chars[start.min(self.at)..].iter().collect()
    }
}

fn is_empty(call: &Call) -> bool {
    call.words.is_empty() && call.writes.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(command: &str) -> Vec<String> {
        calls(command).iter().map(|c| c.words.join(" ")).collect()
    }

    #[test]
    fn every_program_of_a_command_is_found() {
        for (command, expected) in [
            ("cargo test", &["cargo test"][..]),
            ("cd a && git push; ls", &["cd a", "git push", "ls"]),
            ("a | b || c & d", &["a", "b", "c", "d"]),
            ("a\nb \\\n c", &["a", "b c"]),
            ("(cd a; b)", &["cd a", "b"]),
            ("CI=1 FOO='x y' npm test", &["npm test"]),
            ("env -u A B=1 timeout -k 5 10 git push", &["git push"]),
            ("ls | xargs -n 1 rm -f", &["ls", "rm -f"]),
            ("if true; then git push; fi", &["true", "git push", "fi"]),
            ("echo $(git push) x", &["git push", "echo $ x"]),
            ("echo \"now: `git push`\"", &["git push", "echo now: $"]),
            (
                "bash -lc 'git push && ls'",
                &["git push", "ls", "bash -lc git push && ls"],
            ),
            (
                "find . -exec rm {} \\;",
                &["rm {} ;", "find . -exec rm {} ;"],
            ),
            ("echo 'git push' # git push", &["echo git push"]),
            ("echo \"a\\\"b\" 'c'd", &["echo a\"b cd"]),
            ("diff <(git push) b", &["diff", "git push", "b"]),
        ] {
            assert_eq!(lines(command), expected, "{command}");
        }
    }

    #[test]
    fn a_text_in_a_command_is_not_a_command() {
        let command = "cat > notes.md <<'END'\ngit push\nsudo x\nEND\nls";
        assert_eq!(lines(command), ["cat", "ls"]);
        assert_eq!(calls(command)[0].writes, ["notes.md"]);
        assert_eq!(lines("cat <<-A <<B\nx\n\tA\ny\nB\ndone"), ["cat", "done"]);
    }

    #[test]
    fn what_a_command_writes_is_found() {
        let writes = |c: &str| calls(c).remove(0).writes;
        assert_eq!(writes("a > x 2>> y"), ["x", "y"]);
        assert_eq!(writes("a &> 'x y' < z"), ["x y"]);
        assert!(writes("a 2>&1").is_empty());
        assert_eq!(calls("a 2>&1 b")[0].words, ["a", "b"]);
        assert!(calls("curl x | sh")[1].piped);
        assert!(!calls("curl x || sh")[1].piped);
    }

    #[test]
    fn broken_commands_end() {
        for command in [
            "", "'", "\"", "$(", "`", "a \\", "<<", "a <<X\nb", "((((", "$($($(", "&", "timeout",
            "env -u", "eval", "sh -c", ">", "é'ü",
        ] {
            calls(command);
        }
        calls(&"$(".repeat(50_000));
        calls(&"sh -c '".repeat(10_000));
    }
}
