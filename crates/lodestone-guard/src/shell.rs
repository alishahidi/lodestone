//! Reads a shell command well enough to know which programs it starts and which files it writes.
//!
//! It is no shell: what only exists when the command runs, such as what a program prints, stays unknown. Values that the
//! command itself gives to a variable are known.

use std::collections::HashMap;

use crate::bash::{is_deployer, is_publisher, runs_text};

/// How deep commands inside commands are read.
const MAX_DEPTH: usize = 6;

/// Most folders of one `find` that are looked at, and most words that one variable or one list in braces becomes.
const MAX_ROOTS: usize = 20;

/// Most values of a loop.
const MAX_TURNS: usize = 100;

/// Most programs in one command. More is hardly ever honest work, and nobody can judge it.
const MAX_CALLS: usize = 2_000;

/// Most words of all programs together.
const MAX_WORDS: usize = 20_000;

/// One program with its arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Call {
    /// The program and its arguments, without quotes.
    pub words: Vec<String>,
    /// The files that `>` and `>>` write to.
    pub writes: Vec<String>,
    /// The files that `<` reads.
    pub reads: Vec<String>,
    /// It reads what the call before it prints.
    pub piped: bool,
    /// Another command inside it gives it a word or a file: `$(...)` or `<(...)`.
    pub has_inner: bool,
    /// The text that is given to it (`<<END`), when its line ends with that.
    pub text: Option<String>,
    /// The brackets it stands in, the outermost first. A `cd` counts only inside its own.
    pub brackets: Vec<usize>,
    /// The folder that `env -C` puts it in.
    pub place: Option<String>,
    /// The folders that `GIT_DIR` and `GIT_WORK_TREE` name.
    pub git_places: Vec<String>,
    /// Its words hold a script that was read apart.
    pub has_script: bool,
}

impl Call {
    /// The lines of a program that is written in the command itself, after `python3 - <<END`.
    pub fn program_lines(&self) -> impl Iterator<Item = &str> {
        let is_data = self.words.iter().skip(1).any(|w| w != "-");
        let text = self.text.as_deref();
        let text = text.filter(|_| runs_text(name(&self.words)) && !is_data);
        text.unwrap_or_default().lines()
    }
}

/// All that a command starts.
#[derive(Debug, Default)]
pub(crate) struct Command {
    pub calls: Vec<Call>,
    /// Why not all of it could be read.
    pub unread: bool,
}

/// Keywords that stand before a command.
const KEYWORDS: [&str; 11] = [
    "if", "then", "else", "elif", "do", "while", "until", "!", "{", "}", "coproc",
];

/// Shells that take a whole command as text.
pub(crate) const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];

/// The programs that a command starts, in order, also those inside `$(...)`, `sh -c`, `xargs` and
/// the like.
pub(crate) fn read(command: &str) -> Command {
    let mut all = All::default();
    all.read(command, 0, &[]);
    Command {
        calls: all.calls,
        unread: all.unread,
    }
}

#[derive(Default)]
struct All {
    calls: Vec<Call>,
    unread: bool,
    words: usize,
    /// How many brackets there were.
    brackets: usize,
    /// What the variables hold that the command sets itself. One can be several words, as in a loop.
    known: HashMap<String, Vec<String>>,
    /// What the calls before in the same pipe can have named, for `find ... | xargs rm`.
    found: Vec<String>,
}

impl All {
    fn read(&mut self, command: &str, depth: usize, outer: &[usize]) {
        if depth > MAX_DEPTH {
            self.unread = true;
            return;
        }
        let mut reader = Reader::new(command, self.brackets);
        let mut printed: Option<String> = None;
        while let Some(mut call) = reader.next_call() {
            if self.calls.len() > MAX_CALLS {
                self.unread = true;
                return;
            }
            self.brackets = self.brackets.max(reader.seen);
            call.brackets.splice(0..0, outer.iter().copied());
            for inner in std::mem::take(&mut reader.inner) {
                self.apart(&inner, depth, &call.brackets);
            }
            if !call.piped {
                self.found.clear();
                printed = None;
            }
            let given = call.text.clone().or(printed.take());
            // In a loop, the call is there once for each value.
            for turn in 0..self.turns(&call) {
                let mut call = call.clone();
                call.words = self.filled(&call.words, turn);
                // A program and its arguments can stand in one variable.
                let first = call.words.first().filter(|w| w.contains(' '));
                if let Some(first) = first.filter(|_| reader.first_was_variable) {
                    let split: Vec<String> = first.split_whitespace().map(str::to_owned).collect();
                    call.words.splice(0..1, split);
                }
                call.writes = self.filled(&call.writes, turn);
                call.reads = self.filled(&call.reads, turn);
                printed = self.take(call, given.clone(), depth);
            }
            reader.seen = reader.seen.max(self.brackets);
        }
        self.unread |= reader.unread;
        self.brackets = self.brackets.max(reader.seen);
    }

    /// Reads what runs in a shell of its own.
    fn apart(&mut self, command: &str, depth: usize, outer: &[usize]) {
        self.brackets += 1;
        let own = [outer, &[self.brackets]].concat();
        let found = std::mem::take(&mut self.found);
        self.read(command, depth + 1, &own);
        self.found = found;
    }

    /// Reads a script with the words that it gets as `$0`, `$1` and so on.
    fn script(&mut self, script: &str, given: &[String], depth: usize, outer: &[usize]) {
        let before = self.known.clone();
        for (n, word) in given.iter().take(MAX_ROOTS).enumerate() {
            self.known.insert(n.to_string(), vec![word.clone()]);
        }
        let rest: Vec<String> = given.iter().skip(1).take(MAX_ROOTS).cloned().collect();
        self.known.insert("@".into(), rest.clone());
        self.known.insert("*".into(), rest);
        self.apart(script, depth, outer);
        self.known = before;
    }

    /// Takes one call apart into what it starts. Gives what it prints, when that is known.
    fn take(&mut self, mut call: Call, given: Option<String>, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            self.unread = true;
            return None;
        }
        self.words += call.words.len();
        if self.words > MAX_WORDS {
            self.unread = true;
            return None;
        }
        self.remember(&call);
        self.unwrap(&mut call);
        let words = std::mem::take(&mut call.words);
        let outer = call.brackets.clone();
        let args = words.get(1..).unwrap_or_default();
        match name(&words) {
            "eval" => {
                call.has_script = true;
                self.read(&args.join(" "), depth + 1, &outer);
            }
            "trap" | "watch" => {
                call.has_script = true;
                let script: Vec<&str> = args
                    .iter()
                    .map(String::as_str)
                    .filter(|a| !a.starts_with('-'))
                    .collect();
                let count = if name(&words) == "trap" {
                    1
                } else {
                    script.len()
                };
                self.apart(&script[..count.min(script.len())].join(" "), depth, &outer);
            }
            shell if SHELLS.contains(&shell) => {
                if let Some(at) = script_at(&words) {
                    call.has_script = true;
                    self.script(&words[at], &words[at + 1..], depth, &outer);
                } else if let Some(text) = given {
                    self.script(&text, &[], depth, &outer);
                }
            }
            "for" | "select" if args.get(1).is_some_and(|w| w == "in") => {
                let values: Vec<String> = args[2..].iter().take(MAX_TURNS).cloned().collect();
                self.unread |= args.len() > MAX_TURNS + 2;
                self.known.insert(args[0].clone(), values);
            }
            "read" => {
                // Each line of what comes in.
                let names = args.iter().filter(|a| !a.starts_with('-'));
                let found = self.found.clone();
                for name in names {
                    self.known.remove(name);
                    if !found.is_empty() {
                        self.known.insert(name.clone(), found.clone());
                    }
                }
            }
            _ => {}
        }
        for words in started_by_find(&words)
            .into_iter()
            .chain(started_by_runner(&words))
        {
            if self.calls.len() > MAX_CALLS {
                self.unread = true;
                break;
            }
            let started = Call {
                words,
                brackets: outer.clone(),
                place: call.place.clone(),
                git_places: call.git_places.clone(),
                ..Call::default()
            };
            let found = self.found.clone();
            self.take(started, None, depth + 1);
            self.found = found;
        }
        self.find(&words);
        let printed = printed(&words);
        call.words = words;
        self.calls.push(call);
        printed
    }

    /// Keeps what the call gives to variables.
    fn remember(&mut self, call: &Call) {
        let words = call.words.iter();
        let start = words.take_while(|w| KEYWORDS.contains(&w.as_str())).count();
        let own = &call.words[start..];
        let words = match name(own) {
            "export" | "declare" | "local" | "readonly" | "typeset" => &own[1..],
            _ if own.iter().all(|w| is_assignment(w)) => own,
            _ => return,
        };
        for (name, value) in words.iter().filter_map(|w| w.split_once('=')) {
            let name = name.trim_end_matches('+');
            self.known.insert(name.to_owned(), vec![value.to_owned()]);
        }
    }

    /// How many values the variables of a call have at most.
    fn turns(&self, call: &Call) -> usize {
        let words = call.words.iter().chain(&call.writes).chain(&call.reads);
        let mut turns = 1;
        for word in words {
            for (at, _) in word.match_indices('$') {
                let (name, _) = variable(&word[at..]);
                if !matches!(name, "@" | "*") {
                    turns = turns.max(self.known.get(name).map_or(1, Vec::len));
                }
            }
        }
        turns
    }

    /// Words with the values of the variables that are known, and with lists in braces written out. `turn`: which one of
    /// several values.
    fn filled(&mut self, words: &[String], turn: usize) -> Vec<String> {
        let mut all = Vec::new();
        for word in words {
            let mut value = String::new();
            let mut rest = word.as_str();
            while let Some(at) = rest.find('$') {
                let (before, after) = rest.split_at(at);
                value.push_str(before);
                let (name, len) = variable(after);
                match self.known.get(name).filter(|k| !k.is_empty()) {
                    // These are several words, not one after the other.
                    Some(known) if matches!(name, "@" | "*") && word.len() == len => {
                        let (last, others) = known
                            .split_last()
                            .map_or(("", known.as_slice()), |(l, o)| (l.as_str(), o));
                        all.extend_from_slice(others);
                        value.push_str(last);
                    }
                    Some(known) => value.push_str(&known[turn % known.len()]),
                    // `${D:-/a}` says itself what it is then.
                    None => match default_of(&after[..len]) {
                        Some(text) => value.push_str(text),
                        None => value.push_str(&after[..len]),
                    },
                }
                // Doubling again and again would never end.
                if value.len() > MAX_WORDS {
                    self.unread = true;
                    return words.to_vec();
                }
                rest = &after[len..];
            }
            value.push_str(rest);
            if !self.braces(&value, &mut all) {
                self.unread = true;
            }
        }
        all
    }

    /// Writes `{a,b}c` out as `ac` and `bc`. False when that is too much.
    fn braces(&self, word: &str, all: &mut Vec<String>) -> bool {
        let mut open = vec![word.to_owned()];
        let mut count = 0;
        while let Some(word) = open.pop() {
            count += 1;
            if count > MAX_ROOTS * MAX_ROOTS {
                all.push(plain_braces(&word));
                return false;
            }
            // The innermost list first.
            let list = word.find(CLOSE).and_then(|end| {
                let start = word[..end].rfind(OPEN)?;
                Some((start, end, &word[start + OPEN.len_utf8()..end]))
            });
            match list {
                None => all.push(plain_braces(&word)),
                Some((start, end, inside)) => {
                    let (before, after) = (&word[..start], &word[end + CLOSE.len_utf8()..]);
                    if inside.contains(COMMA) {
                        let parts = inside.split(COMMA).rev();
                        open.extend(parts.map(|p| format!("{before}{p}{after}")));
                    } else {
                        open.push(format!("{before}{{{inside}}}{after}"));
                    }
                }
            }
        }
        true
    }

    /// What the next call in the pipe can get from this one: the names of files.
    fn find(&mut self, words: &[String]) {
        match name(words) {
            "find" | "fd" => {
                let roots = roots_of_find(words).into_iter();
                self.found.extend(roots.map(|root| format!("{root}/{{}}")));
            }
            _ => {
                let args = words
                    .iter()
                    .skip(1)
                    .filter(|a| !a.starts_with('-') && a.len() < 1_000);
                let mut paths: Vec<String> = args.filter(|a| a.contains('/')).cloned().collect();
                self.found.append(&mut paths);
            }
        }
        self.found.truncate(MAX_ROOTS);
    }

    /// Leaves only the program that is really started: without `A=b`, `env`, `timeout 5` and others that only start
    /// another one.
    fn unwrap(&mut self, call: &mut Call) {
        for name in ["GIT_DIR", "GIT_WORK_TREE"] {
            call.git_places
                .extend(self.known.get(name).into_iter().flatten().cloned());
        }
        loop {
            let first = call.words.first().cloned().unwrap_or_default();
            if let Some((name, value)) = first.split_once('=').filter(|_| is_assignment(&first)) {
                if matches!(name, "GIT_DIR" | "GIT_WORK_TREE") {
                    call.git_places.push(value.to_owned());
                }
                call.words.remove(0);
                continue;
            }
            if KEYWORDS.contains(&first.as_str()) {
                call.words.remove(0);
                continue;
            }
            // What these options take is a word of its own. And how many words come before the program.
            let (with_value, skip): (&[&str], usize) = match name(&call.words) {
                "function" => (&[], 1),
                "time" => (&["-f", "-o", "--format", "--output"], 0),
                "env" => (&["-u", "-C", "--unset", "--chdir"], 0),
                "nice" => (&["-n"], 0),
                "ionice" => (&["-c", "-n", "--class", "--classdata"], 0),
                "timeout" => (&["-k", "-s", "--kill-after", "--signal"], 1),
                "flock" => (&["-w", "-E", "--timeout", "--conflict-exit-code"], 1),
                "xargs" | "parallel" => (&XARGS_WITH_VALUE, 0),
                "stdbuf" => (&["-i", "-o", "-e"], 0),
                // It only says where the program is.
                "command" if call.words.get(1).is_some_and(|w| w == "-v" || w == "-V") => return,
                "exec" => (&["-a"], 0),
                "cross-env" | "corepack" | "command" | "nohup" | "setsid" | "builtin"
                | "busybox" => (&[], 0),
                _ => return,
            };
            let starter = name(&call.words).to_owned();
            let mut at = 1;
            let mut mark = None;
            let mut script = None;
            while let Some(word) = call
                .words
                .get(at)
                .filter(|w| w.starts_with('-') && *w != "-")
            {
                let value = call.words.get(at + 1);
                let step = 1 + usize::from(with_value.contains(&word.as_str()));
                match (starter.as_str(), word.as_str()) {
                    ("env", "-C" | "--chdir") => call.place = value.cloned(),
                    ("env", w) if w.starts_with("--chdir=") => call.place = Some(w[8..].to_owned()),
                    ("env", "-S" | "--split-string") => script = value.cloned(),
                    ("env", w) if w.starts_with("-S") => script = Some(w[2..].to_owned()),
                    ("env", w) if w.starts_with("--split-string=") => {
                        script = Some(w[15..].to_owned())
                    }
                    ("xargs", "-I" | "--replace") => mark = value.cloned(),
                    ("xargs", w) if w.starts_with("-I") => mark = Some(w[2..].to_owned()),
                    ("xargs", "-i") => mark = Some("{}".into()),
                    ("xargs", w) if w.starts_with("--replace=") => mark = Some(w[10..].to_owned()),
                    _ => {}
                }
                at += step;
                if script.is_some() {
                    at += usize::from(matches!(word.as_str(), "-S" | "--split-string"));
                    break;
                }
            }
            at += skip;
            // `flock file -c 'text'`
            if starter == "flock" && call.words.get(at).is_some_and(|w| w == "-c") {
                call.words.splice(..at, ["sh".to_owned()]);
                continue;
            }
            let mut words = call.words.split_off(at.min(call.words.len()));
            if let Some(script) = script {
                words.splice(0..0, script.split_whitespace().map(str::to_owned));
            }
            if starter == "xargs" || starter == "parallel" {
                let mark = mark.or((starter == "parallel").then(|| "{}".to_owned()));
                words = self.with_found(words, mark.as_deref());
            }
            call.words = words;
        }
    }

    /// Puts what the calls before can have named into what `xargs` starts.
    fn with_found(&self, mut words: Vec<String>, mark: Option<&str>) -> Vec<String> {
        // Nobody knows what it gets, only that it is something.
        let mut found = self.found.clone();
        if found.is_empty() {
            found.push("{}".into());
        }
        match mark.filter(|m| !m.is_empty() && words.iter().any(|w| w.contains(m))) {
            Some(mark) => words
                .iter()
                .flat_map(|w| replaced(w, mark, &found))
                .collect(),
            None => {
                words.append(&mut found);
                words
            }
        }
    }
}

/// Options of `xargs` that take a word of their own.
const XARGS_WITH_VALUE: [&str; 16] = [
    "-I",
    "-n",
    "-P",
    "-L",
    "-d",
    "-a",
    "-s",
    "-E",
    "-j",
    "--max-args",
    "--max-procs",
    "--max-chars",
    "--max-lines",
    "--delimiter",
    "--arg-file",
    "--jobs",
];

/// Marks for what stands in braces outside of quotes. They are for nobody to use, so no text has them.
const OPEN: char = '\u{f0001}';
const CLOSE: char = '\u{f0002}';
const COMMA: char = '\u{f0003}';

fn plain_braces(word: &str) -> String {
    word.replace(OPEN, "{")
        .replace(CLOSE, "}")
        .replace(COMMA, ",")
}

/// The word once for each value of the mark in it. A word with spaces is a script, and stays one word for each.
fn replaced(word: &str, mark: &str, values: &[String]) -> Vec<String> {
    if word.contains(mark) {
        values.iter().map(|v| word.replace(mark, v)).collect()
    } else {
        vec![word.to_owned()]
    }
}

/// What `${D:-/a}` is when `D` is not set.
fn default_of(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('$')?.trim_start_matches([OPEN, '{']);
    let inner = inner.trim_end_matches([CLOSE, '}']);
    let (_, value) = inner.split_once(":-").or_else(|| inner.split_once(":="))?;
    Some(value)
}

/// The name of the variable at the start of a text, and how long that is with its `$`.
fn variable(text: &str) -> (&str, usize) {
    let rest = &text[1..];
    if let Some(inner) = rest.strip_prefix(OPEN).or_else(|| rest.strip_prefix('{')) {
        let start = text.len() - inner.len();
        let end = inner.find([CLOSE, '}']);
        return match end {
            Some(end) => {
                let close = inner[end..].chars().next().map_or(0, char::len_utf8);
                // `${D:?}`, `${D%/}` and `${D[0]}` are still about `D`.
                let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '*');
                let name = inner[..end].find(|c| !is_name(c)).unwrap_or(end);
                (&inner[..name], start + end + close)
            }
            None => ("", 1),
        };
    }
    let first = rest.chars().next().unwrap_or(' ');
    let len = if first.is_ascii_digit() || matches!(first, '@' | '*') {
        1
    } else {
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        rest.find(|c| !is_name(c)).unwrap_or(rest.len())
    };
    (&rest[..len], 1 + len)
}

/// What `echo` and `printf` print, as far as that is in their words.
fn printed(words: &[String]) -> Option<String> {
    let args = words.get(1..).unwrap_or_default();
    let options = match name(words) {
        "echo" => ["-e", "-n", "-E", "-ne", "-en"].as_slice(),
        "printf" => &["--"],
        _ => return None,
    };
    let count = args
        .iter()
        .take_while(|w| options.contains(&w.as_str()))
        .count();
    let text = args[count..].join("\n");
    let text = if name(words) == "echo" {
        text.replace('\n', " ")
    } else {
        text
    };
    Some(text.replace("\\n", "\n").replace("%s", ""))
}

/// What `find -exec` starts. `{}` becomes something in each folder that it looks in.
fn started_by_find(words: &[String]) -> Vec<Vec<String>> {
    let is_exec = |w: &String| {
        matches!(w.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir")
            || name(words) == "fd" && matches!(w.as_str(), "-x" | "-X" | "--exec" | "--exec-batch")
    };
    if !matches!(name(words), "find" | "fd") || !words.iter().any(is_exec) {
        return Vec::new();
    }
    let roots: Vec<String> = roots_of_find(words)
        .iter()
        .map(|r| format!("{r}/{{}}"))
        .collect();
    let mut found = Vec::new();
    for part in words.split(is_exec).skip(1) {
        let end = part.iter().position(|w| w == ";" || w == "+");
        let part = &part[..end.unwrap_or(part.len())];
        found.push(
            part.iter()
                .flat_map(|w| replaced(w, "{}", &roots))
                .collect(),
        );
    }
    found
}

/// What `npx`, `uv run` and the like start.
fn started_by_runner(words: &[String]) -> Option<Vec<String>> {
    let args = words.get(1..).unwrap_or_default();
    let first = args.first().map_or("", String::as_str);
    let skip = match (name(words), first) {
        ("npx" | "bunx" | "uvx", _) => 0,
        ("npm" | "pnpm" | "yarn" | "bun", "exec" | "dlx" | "x") => 1,
        ("uv" | "poetry" | "pipx" | "pdm" | "hatch", "run") => 1,
        ("npm" | "pnpm" | "yarn" | "bun", tool) if is_publisher(tool) || is_deployer(tool) => 0,
        ("git", "submodule") => 1 + args.iter().position(|a| a == "foreach")?,
        _ => return None,
    };
    let mut args = args.get(skip..)?;
    while let Some(option) = args.first().filter(|a| a.starts_with('-')) {
        if matches!(option.as_str(), "-c" | "--call") {
            return Some(["sh".into(), "-c".into(), args.get(1)?.clone()].into());
        }
        let has_value = matches!(
            option.as_str(),
            "-p" | "--package" | "--with" | "--from" | "--python" | "-F" | "--filter"
        );
        args = args.get(1 + usize::from(has_value)..)?;
    }
    if name(words) == "git" {
        return Some(["sh".into(), "-c".into(), args.join(" ")].into());
    }
    // `vsce@latest` is `vsce`.
    let mut started = args.to_vec();
    let tool = started.first_mut()?;
    if let Some(at) = tool.rfind('@').filter(|at| *at > 0) {
        tool.truncate(at);
    }
    Some(started)
}

/// The folders that `find` looks in.
pub(crate) fn roots_of_find(words: &[String]) -> Vec<String> {
    let args = words.iter().skip(1);
    let roots: Vec<String> = if name(words) == "fd" {
        let found = args.filter(|w| !w.starts_with('-')).skip(1);
        found.take(MAX_ROOTS).cloned().collect()
    } else {
        let args = args.skip_while(|w| matches!(w.as_str(), "-H" | "-L" | "-P"));
        let roots = args.take_while(|w| !w.starts_with('-') && *w != "!" && *w != "(");
        roots.take(MAX_ROOTS).cloned().collect()
    };
    if roots.is_empty() {
        return vec![".".into()];
    }
    roots
}

/// The name of the program, without its folder.
pub(crate) fn name(words: &[String]) -> &str {
    let first = words.first().map_or("", String::as_str);
    first.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// Where the text stands that a shell is told to run.
fn script_at(words: &[String]) -> Option<usize> {
    let is_c = |w: &String| w.starts_with('-') && !w.starts_with("--") && w.contains('c');
    let mut at = 1;
    let mut found = false;
    // `-o pipefail` and `-O extglob` take a word, and options can also come after `-c`.
    while let Some(word) = words.get(at).filter(|w| w.starts_with(['-', '+'])) {
        found |= is_c(word);
        at += 1 + usize::from(!word.starts_with("--") && word.ends_with(['o', 'O']));
    }
    (found && at < words.len()).then_some(at)
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let name = name.trim_end_matches('+');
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
    /// The ends of the texts (`<<END`) that begin after this line, and whether commands inside them run.
    texts: Vec<(String, bool)>,
    /// The brackets that are open, and how many there were.
    brackets: Vec<usize>,
    seen: usize,
    /// Something was opened and never closed, so the rest may mean something else.
    unread: bool,
    /// The first word of the call began with a variable.
    first_was_variable: bool,
    /// How many `case` are open.
    cases: usize,
    /// The word that was read last had quotes.
    had_quotes: bool,
    /// How often `((` was no sum. Each time the text is read again.
    again: usize,
}

/// Most times that a text is read again.
const MAX_AGAIN: usize = 50;

/// What a word is for.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Word,
    Write,
    Read,
    /// A text, or a number of an open file. Not of interest.
    Other,
    /// A number of an open file or a file, after `>&`.
    Copy,
    /// The text itself.
    Text,
    /// The end of a text that follows.
    End,
}

impl Reader {
    fn new(command: &str, seen: usize) -> Self {
        Self {
            chars: command.chars().collect(),
            at: 0,
            piped: false,
            inner: Vec::new(),
            texts: Vec::new(),
            brackets: Vec::new(),
            seen,
            unread: false,
            first_was_variable: false,
            cases: 0,
            had_quotes: false,
            again: 0,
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
                '(' if self.peek(1) == Some('(') && self.sum() => {}
                // A list of words: `tools=(git sudo)`.
                '(' if self.at > 0
                    && self.chars[self.at - 1] == '='
                    && call.words.last().is_some_and(|w| is_assignment(w)) =>
                {
                    self.at += 1;
                    let inside = self.until_closed();
                    self.commands_in(&inside);
                }
                ';' if self.cases > 0 && self.peek(1) == Some(';') => {
                    self.at += 2;
                    self.eat("&");
                    self.pattern();
                    if !is_empty(&call) {
                        call.brackets.clone_from(&self.brackets);
                        return Some(call);
                    }
                }
                '\n' | ';' | '|' | '(' | ')' => {
                    self.at += 1;
                    let is_pipe = c == '|' && !self.eat("|");
                    if is_pipe {
                        self.eat("&");
                    }
                    if c == '\n' {
                        call.text = self.take_texts().or(call.text);
                    }
                    call.brackets.clone_from(&self.brackets);
                    match c {
                        '(' => {
                            self.seen += 1;
                            self.brackets.push(self.seen);
                        }
                        // The one of `case` closes nothing.
                        ')' => drop(self.brackets.pop()),
                        _ => {}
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
                        call.brackets.clone_from(&self.brackets);
                        return Some(call);
                    }
                }
                '&' | '<' | '>' => {
                    role = self.redirect();
                    call.has_inner |= self.peek(0) == Some('(');
                }
                _ => {
                    if call.words.is_empty() {
                        self.first_was_variable = c == '$';
                    }
                    let inner = self.inner.len();
                    let word = self.word();
                    call.has_inner |= self.inner.len() > inner;
                    // `2>` names an open file, not an argument.
                    let is_number = word.chars().all(|c| c.is_ascii_digit());
                    let is_open_file =
                        is_number && !word.is_empty() && matches!(self.peek(0), Some('<' | '>'));
                    match std::mem::replace(&mut role, Role::Word) {
                        Role::Word if is_open_file => {}
                        Role::Word => {
                            let is_case =
                                |w: &String| KEYWORDS.contains(&w.as_str()) || w == "case";
                            let starts = call
                                .words
                                .iter()
                                .take_while(|w| is_case(w))
                                .any(|w| w == "case");
                            if starts && word == "in" {
                                self.cases += 1;
                                self.pattern();
                                return Some(Call {
                                    words: vec!["case".into()],
                                    ..call
                                });
                            }
                            if call.words.is_empty() && word == "esac" {
                                self.cases = self.cases.saturating_sub(1);
                            }
                            call.words.push(word);
                        }
                        Role::Write => call.writes.push(word),
                        Role::Read => call.reads.push(word),
                        Role::Other => {}
                        Role::Copy if is_number || word == "-" => {}
                        Role::Copy => call.writes.push(word),
                        Role::Text => call.text = Some(word),
                        Role::End => self.texts.push((plain_braces(&word), !self.had_quotes)),
                    }
                }
            }
        }
        call.brackets.clone_from(&self.brackets);
        (!is_empty(&call)).then_some(call)
    }

    /// Reads `>`, `<<` and the like, and says what the next word is.
    fn redirect(&mut self) -> Role {
        for (text, role) in [
            ("&>>", Role::Write),
            ("&>", Role::Write),
            ("<<<", Role::Text),
            ("<<-", Role::End),
            ("<<", Role::End),
            ("<&", Role::Other),
            (">&", Role::Copy),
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
            Role::Read
        }
    }

    /// Goes past the words of a `case` that are compared, up to their `)`. They start nothing.
    fn pattern(&mut self) {
        loop {
            match self.peek(0) {
                Some(c) if c.is_whitespace() => self.at += 1,
                Some('#') => self.skip_line(),
                _ => break,
            }
        }
        let ends = "esac"
            .chars()
            .enumerate()
            .all(|(n, c)| self.peek(n) == Some(c));
        if ends {
            return;
        }
        self.eat("(");
        while let Some(c) = self.peek(0) {
            self.at += 1;
            match c {
                ')' => return,
                '\\' => self.at += 1,
                '\'' | '"' => {
                    while self.peek(0).is_some_and(|q| q != c) {
                        self.at += 1;
                    }
                    self.at += 1;
                }
                _ => {}
            }
        }
        self.unread = true;
    }

    fn skip_line(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.at += 1;
        }
    }

    /// Goes past a sum, `((1 << 2))`. False when it is something else.
    fn sum(&mut self) -> bool {
        let start = self.at;
        if self.again > MAX_AGAIN {
            self.unread = true;
            return false;
        }
        self.at += 2;
        let was_unread = self.unread;
        let inside = self.closed('+');
        if self.eat(")") {
            self.commands_in(&inside);
            return true;
        }
        self.again += 1;
        self.unread = was_unread;
        self.at = start;
        false
    }

    /// Keeps the commands that run inside a text without quotes, such as `$(...)` after `<<END`.
    fn commands_in(&mut self, text: &str) {
        let mut reader = Reader::new(text, 0);
        while let Some(c) = reader.peek(0) {
            match c {
                '\\' => reader.at += 1,
                '$' if reader.peek(1) == Some('(') => {
                    reader.at += 2;
                    let inner = reader.until_closed();
                    self.inner.push(inner);
                    continue;
                }
                '`' => {
                    let start = (reader.at + 1).min(reader.chars.len());
                    let inner: String = reader.chars[start..]
                        .iter()
                        .take_while(|c| **c != '`')
                        .collect();
                    reader.at = start + inner.chars().count();
                    self.inner.push(inner);
                }
                _ => {}
            }
            reader.at += 1;
        }
        self.unread |= reader.unread;
    }

    /// Takes the texts whose ends were named on the line before. They are data, not commands, unless
    /// a shell reads them.
    fn take_texts(&mut self) -> Option<String> {
        let mut text = None;
        for (end, runs) in std::mem::take(&mut self.texts) {
            let mut own = String::new();
            while self.at < self.chars.len() {
                let start = self.at;
                self.skip_line();
                let line: String = self.chars[start..self.at].iter().collect();
                self.at += 1;
                if line.trim() == end {
                    break;
                }
                own.push_str(&line);
                own.push('\n');
            }
            if runs {
                self.commands_in(&own);
            }
            text.get_or_insert_with(String::new).push_str(&own);
        }
        text
    }

    /// One word, without its quotes.
    fn word(&mut self) -> String {
        let mut word = String::new();
        let mut quote: Option<char> = None;
        self.had_quotes = false;
        while let Some(c) = self.peek(0) {
            match (c, quote) {
                ('\'', None) => {
                    self.had_quotes = true;
                    self.at += 1;
                    while let Some(c) = self.peek(0).filter(|c| *c != '\'') {
                        word.push(c);
                        self.at += 1;
                    }
                    self.unread |= self.peek(0).is_none();
                }
                ('$', None) if self.peek(1) == Some('\'') => {
                    self.at += 2;
                    self.escaped(&mut word);
                }
                ('$', None) if self.peek(1) == Some('"') => {}
                ('"', None) => {
                    self.had_quotes = true;
                    quote = Some('"');
                }
                ('"', Some(_)) => quote = None,
                ('\\', _) => {
                    self.had_quotes = true;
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
                    self.unread |= self.peek(0).is_none();
                    self.inner.push(inner);
                    word.push('$');
                }
                ('$', _)
                    if self.peek(1) == Some('(') && self.peek(2) == Some('(') && {
                        self.at += 1;
                        let is_sum = self.sum();
                        self.at -= usize::from(!is_sum);
                        is_sum
                    } =>
                {
                    word.push('$');
                    continue;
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
                ('{', None) => word.push(OPEN),
                ('}', None) => word.push(CLOSE),
                (',', None) => word.push(COMMA),
                _ => word.push(c),
            }
            self.at += 1;
        }
        self.unread |= quote.is_some();
        word
    }

    /// Reads on after `$'`, where `\n` and the like are characters.
    fn escaped(&mut self, word: &mut String) {
        self.had_quotes = true;
        while let Some(c) = self.peek(0) {
            match c {
                '\'' => return,
                '\\' => {
                    self.at += 1;
                    let kind = self.peek(0).unwrap_or('\\');
                    let (radix, most) = match kind {
                        'x' => (16, 2),
                        'u' => (16, 4),
                        'U' => (16, 8),
                        '0'..='7' => (8, 3),
                        _ => {
                            word.push(match kind {
                                'n' => '\n',
                                't' => '\t',
                                'r' => '\r',
                                other => other,
                            });
                            self.at += 1;
                            continue;
                        }
                    };
                    self.at += usize::from(radix == 16);
                    let mut code = 0;
                    for _ in 0..most {
                        let Some(digit) = self.peek(0).and_then(|c| c.to_digit(radix)) else {
                            break;
                        };
                        code = code * radix + digit;
                        self.at += 1;
                    }
                    word.push(char::from_u32(code).unwrap_or('?'));
                    continue;
                }
                c => word.push(c),
            }
            self.at += 1;
        }
        self.unread = true;
    }

    /// The text up to the bracket that closes the one before it.
    fn until_closed(&mut self) -> String {
        self.closed('(')
    }

    /// The same for a bracket of a command, or `+` for that of a sum.
    fn closed(&mut self, first: char) -> String {
        let start = self.at.min(self.chars.len());
        // What is open: brackets, double quotes, in which only `$(` opens one, and sums.
        let mut open = vec![first];
        let mut texts: Vec<String> = Vec::new();
        while let Some(c) = self.peek(0) {
            let quoted = open.last() == Some(&'"');
            let in_sum = open.last() == Some(&'+');
            let before = self.at.checked_sub(1).map_or('\n', |at| self.chars[at]);
            match c {
                '\\' => self.at += 1,
                '"' if quoted => drop(open.pop()),
                '"' => open.push('"'),
                '$' if quoted && self.peek(1) == Some('(') => {
                    self.at += 1;
                    let is_sum = self.peek(1) == Some('(');
                    open.push(if is_sum { '+' } else { '(' });
                }
                _ if quoted => {}
                '\'' => {
                    self.at += 1;
                    while self.peek(0).is_some_and(|c| c != '\'') {
                        self.at += 1;
                    }
                }
                '#' if !in_sum && (before.is_whitespace() || before == ';') => {
                    self.skip_line();
                    continue;
                }
                '<' if !in_sum && self.eat("<<<") => continue,
                '<' if !in_sum && self.eat("<<") => {
                    self.eat("-");
                    while matches!(self.peek(0), Some(' ' | '\t')) {
                        self.at += 1;
                    }
                    let mut end = String::new();
                    while let Some(c) = self.peek(0).filter(|c| {
                        !c.is_whitespace() && !matches!(c, ')' | ';' | '|' | '&' | '<' | '>')
                    }) {
                        if !matches!(c, '\'' | '"' | '\\') {
                            end.push(c);
                        }
                        self.at += 1;
                    }
                    texts.push(end);
                    continue;
                }
                '\n' if !texts.is_empty() => {
                    self.at += 1;
                    for end in std::mem::take(&mut texts) {
                        while self.at < self.chars.len() {
                            let from = self.at;
                            self.skip_line();
                            let line: String = self.chars[from..self.at].iter().collect();
                            self.at += 1;
                            if line.trim() == end {
                                break;
                            }
                        }
                    }
                    continue;
                }
                '(' if self.peek(1) == Some('(') && !in_sum => open.push('+'),
                '(' => open.push(if in_sum { '+' } else { '(' }),
                ')' => drop(open.pop()),
                _ => {}
            }
            self.at += 1;
            if open.is_empty() {
                return self.chars[start..self.at - 1].iter().collect();
            }
        }
        self.unread = true;
        self.at = self.chars.len();
        self.chars[start..].iter().collect()
    }
}

fn is_empty(call: &Call) -> bool {
    call.words.is_empty() && call.writes.is_empty() && call.reads.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calls(command: &str) -> Vec<Call> {
        read(command).calls
    }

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
            ("ls | xargs -n 1 rm -f", &["ls", "rm -f {}"]),
            ("if true; then git push; fi", &["true", "git push", "fi"]),
            ("echo $(git push) x", &["git push", "echo $ x"]),
            ("echo \"now: `git push`\"", &["git push", "echo now: $"]),
            (
                "bash -lc 'git push && ls'",
                &["git push", "ls", "bash -lc git push && ls"],
            ),
            (
                "find . -exec rm {} \\;",
                &["rm ./{}", "find . -exec rm {} ;"],
            ),
            ("echo 'git push' # git push", &["echo git push"]),
            ("echo \"a\\\"b\" 'c'd", &["echo a\"b cd"]),
            (
                "echo \"$(printf \"it's done\")\" && git push",
                &["printf it's done", "echo $", "git push"],
            ),
            ("bash <<'END'\ngit push\nEND", &["git push", "bash"]),
            ("echo git push | sh", &["echo git push", "git push", "sh"]),
            ("command -v sudo", &["command -v sudo"]),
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
        calls(&format!("find . {}", "-exec x ".repeat(50_000)));
        calls(&"(a;".repeat(5_000));
        calls(&"$(".repeat(50_000));
        calls(&"sh -c '".repeat(10_000));
    }
}
