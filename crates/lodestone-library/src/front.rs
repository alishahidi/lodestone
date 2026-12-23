//! Reads the fields at the top of a file that a person wrote. It takes a little more than Claude Code does,
//! such as a colon inside a description, and says when it cannot read them.

/// The value of a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    /// A text.
    Text(String),
    /// Several texts.
    List(Vec<String>),
    /// Something with fields of its own.
    Other,
}

/// A file: its fields in their order, and the text below them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Front<'a> {
    fields: Vec<(String, Value)>,
    pub(crate) text: &'a str,
}

impl<'a> Front<'a> {
    /// Splits a file. `None` when its fields are broken.
    pub(crate) fn read(file: &'a str) -> Option<Self> {
        let file = file.trim_start_matches('\u{feff}');
        let nothing = Self {
            fields: vec![],
            text: file,
        };
        let begin = file
            .strip_prefix("---\n")
            .or_else(|| file.strip_prefix("---\r\n"));
        let Some(rest) = begin else {
            return Some(nothing);
        };
        let mut at = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                let text = &rest[at + line.len()..];
                let fields = fields_in(&rest[..at])?;
                return Some(Self { fields, text });
            }
            at += line.len();
        }
        Some(nothing)
    }

    /// A field as one text. A list is joined with commas.
    pub(crate) fn text_of(&self, name: &str) -> Option<String> {
        match self.get(name)? {
            Value::Text(text) => Some(text.clone()),
            Value::List(values) => Some(values.join(", ")),
            Value::Other => None,
        }
    }

    /// A field as several texts. One text is split at its commas.
    pub(crate) fn list_of(&self, name: &str) -> Vec<String> {
        match self.get(name) {
            Some(Value::Text(text)) => split(text),
            Some(Value::List(values)) => values.clone(),
            _ => vec![],
        }
    }

    /// The names of the fields that are not among these, and those of them that cannot be used.
    pub(crate) fn others(&self, known: &[&str]) -> Vec<&str> {
        let is_other = |(name, value): &&(String, Value)| {
            !known.contains(&name.as_str()) || *value == Value::Other
        };
        let others = self.fields.iter().filter(is_other);
        others.map(|(name, _)| name.as_str()).collect()
    }

    fn get(&self, name: &str) -> Option<&Value> {
        let found = self.fields.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value)
    }
}

/// Splits at commas, but not inside `(...)`, `{...}` or `[...]`.
pub(crate) fn split(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0_usize;
    for c in text.chars() {
        match c {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        match parts.last_mut() {
            Some(part) if c != ',' || depth > 0 => part.push(c),
            _ => parts.push(String::new()),
        }
    }
    let parts = parts.iter().map(|p| p.trim().to_owned());
    parts.filter(|p| !p.is_empty()).collect()
}

fn fields_in(text: &str) -> Option<Vec<(String, Value)>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut fields = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        at += 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        // Everything that belongs to a field stands further in, or is a list.
        let is_below = |l: &&&str| {
            l.trim().is_empty() || l.starts_with([' ', '\t']) || **l == "-" || l.starts_with("- ")
        };
        let below: Vec<&str> = lines[at..].iter().take_while(is_below).copied().collect();
        at += below.len();
        let (name, rest) = line.split_once(':')?;
        if name.starts_with([' ', '\t', '-']) {
            return None;
        }
        fields.push((unquoted(name)?, value(rest.trim(), &below)?));
    }
    Some(fields)
}

fn value(first: &str, below: &[&str]) -> Option<Value> {
    if let Some(folds) = block_sign(first) {
        return Some(Value::Text(block(below, folds)));
    }
    if let Some(list) = first.strip_prefix('[') {
        // It can go on in the next lines.
        let whole = format!("{list} {}", below.join(" "));
        let whole = without_note(whole.trim());
        let Some(inner) = whole.strip_suffix(']') else {
            // `[module] and more` is no list, but everybody knows what is meant.
            let is_text = below.is_empty() && whole.contains(']');
            return is_text.then(|| Value::Text(format!("[{whole}")));
        };
        let values = quoted_parts(inner)?.into_iter().filter(|v| !v.is_empty());
        return Some(Value::List(values.collect()));
    }
    let below: Vec<&str> = below
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if !first.is_empty() && !first.starts_with('#') {
        // A text that goes on in the next lines.
        let text = [&[first], &below[..]].concat().join(" ");
        return Some(Value::Text(unquoted(&text)?));
    }
    if below.is_empty() {
        return Some(Value::Text(String::new()));
    }
    let items = below.iter().map(|l| l.strip_prefix('-').map(str::trim));
    let Some(items) = items.collect::<Option<Vec<_>>>() else {
        return Some(Value::Other);
    };
    let values: Option<Vec<String>> = items.into_iter().map(unquoted).collect();
    Some(Value::List(values?))
}

/// Whether a value begins a block of lines, and whether these become one line.
fn block_sign(first: &str) -> Option<bool> {
    let sign = without_note(first);
    let rest = sign.strip_prefix(['|', '>'])?;
    let is_sign = rest.chars().all(|c| "+-".contains(c) || c.is_ascii_digit());
    is_sign.then(|| sign.starts_with('>'))
}

fn block(lines: &[&str], folds: bool) -> String {
    let said = lines.iter().filter(|l| !l.trim().is_empty());
    let depth = said.map(|l| l.len() - l.trim_start().len()).min();
    let cut = |l: &&str| l.get(depth.unwrap_or(0)..).unwrap_or_default().to_owned();
    let lines: Vec<String> = lines.iter().map(cut).collect();
    let text = lines.join("\n");
    if !folds {
        return text.trim_end().to_owned();
    }
    // Only an empty line begins a new one.
    let parts = text.split("\n\n").map(|part| part.replace('\n', " "));
    parts.collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// A value without its quotes, and without the note behind it.
fn unquoted(value: &str) -> Option<String> {
    let value = value.trim();
    if value.starts_with('"') {
        let end = end_of_quote(value, '"')?;
        return serde_json::from_str(&value[..end]).ok();
    }
    if value.starts_with('\'') {
        let end = end_of_quote(value, '\'')?;
        return Some(value[1..end - 1].replace("''", "'"));
    }
    Some(without_note(value).to_owned())
}

/// The place behind the closing quote.
fn end_of_quote(value: &str, quote: char) -> Option<usize> {
    let mut chars = value.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        if quote == '"' && c == '\\' {
            chars.next();
        } else if c == quote {
            if quote == '\'' && chars.peek().is_some_and(|(_, next)| *next == quote) {
                chars.next();
                continue;
            }
            return Some(at + 1);
        }
    }
    None
}

/// Splits the inside of `[...]` at its commas, but not inside quotes.
fn quoted_parts(inner: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    let mut rest = inner.trim();
    while !rest.is_empty() {
        let end = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => end_of_quote(rest, quote)?,
            _ => 0,
        };
        let comma = split_at_comma(&rest[end..]).map_or(rest.len(), |at| end + at);
        parts.push(unquoted(&rest[..comma])?);
        rest = rest.get(comma + 1..).unwrap_or_default().trim_start();
    }
    Some(parts)
}

/// The first comma outside of brackets.
fn split_at_comma(text: &str) -> Option<usize> {
    let mut depth = 0_i32;
    for (at, c) in text.char_indices() {
        match c {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ',' if depth <= 0 => return Some(at),
            _ => {}
        }
    }
    None
}

fn without_note(value: &str) -> &str {
    value.find(" #").map_or(value, |at| &value[..at]).trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(fields: &str) -> Option<Value> {
        let file = format!("---\n{fields}\nlast: 1\n---\nText.\n");
        let front = Front::read(&file)?;
        assert_eq!(front.text, "Text.\n", "{fields}");
        assert_eq!(front.text_of("last").as_deref(), Some("1"), "{fields}");
        front.get("x").cloned()
    }

    #[test]
    fn a_text_is_read_in_every_form() {
        for (fields, text) in [
            ("x: Use it: always", "Use it: always"),
            ("x: \"a \\\"b\\\": c\" # note", "a \"b\": c"),
            ("x: 'it''s'", "it's"),
            ("x: a # note", "a"),
            ("x: C#, and more", "C#, and more"),
            ("x: one\n  two\n  three", "one two three"),
            ("x: >-\n  one\n  two\n\n  three", "one two\nthree"),
            ("x: |\n  one\n    two\n", "one\n  two"),
            ("x: [module] <text>", "[module] <text>"),
            ("x:", ""),
        ] {
            assert_eq!(field(fields), Some(Value::Text(text.into())), "{fields}");
        }
    }

    #[test]
    fn a_list_is_read_in_every_form() {
        let list = Value::List(vec!["Read".into(), "Bash(git log:*, x)".into()]);
        for fields in [
            "x: [Read, \"Bash(git log:*, x)\"]",
            "x: [ Read, Bash(git log:*, x) ] # note",
            "x: [\n  Read,\n  'Bash(git log:*, x)',\n  ]",
            "x:\n  - Read\n  - \"Bash(git log:*, x)\"",
            "x:\n- Read\n- Bash(git log:*, x) # note",
        ] {
            assert_eq!(field(fields), Some(list.clone()), "{fields}");
        }
        let file = "---\nx: Read, Bash(git log:*, x)\n---\n";
        let front = Front::read(file).unwrap();
        assert_eq!(Value::List(front.list_of("x")), list);
    }

    #[test]
    fn what_cannot_be_read_is_not_guessed() {
        assert_eq!(field("x:\n  a: 1\n  b: 2"), Some(Value::Other));
        for broken in ["x: [a", "x: \"a", "x: 'a", "just words", "  x: 1"] {
            assert_eq!(
                Front::read(&format!("---\n{broken}\n---\nT")),
                None,
                "{broken}"
            );
        }
        // No fields at all is fine, and so is a line that only looks like the beginning.
        for text in ["Text.\n---\n", "---\nnever closed\n", ""] {
            assert_eq!(Front::read(text).unwrap().text, text);
        }
        let front = Front::read("---\r\na: 1\r\nb:\r\n  c: 2\r\n---\r\nT").unwrap();
        assert_eq!((front.others(&["a", "b"]), front.text), (vec!["b"], "T"));
    }
}
