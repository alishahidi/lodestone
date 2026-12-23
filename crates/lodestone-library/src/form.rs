//! The fields at the top of a file, in a form that Claude Code always reads. It skips a file whose
//! fields are broken, without a word.

use serde_json::Value;

/// A file with fields and a text.
pub(crate) struct Form {
    fields: String,
}

impl Form {
    pub(crate) fn new() -> Self {
        Self {
            fields: String::new(),
        }
    }

    /// Adds a field. One without a value is left out.
    pub(crate) fn field(mut self, name: &str, value: &str) -> Self {
        if !value.is_empty() {
            self.fields
                .push_str(&format!("{name}: {}\n", quoted(value)));
        }
        self
    }

    /// Adds a field with several values. One without any is left out: an empty list of tools would
    /// look like "no tools", and means all of them.
    pub(crate) fn list(mut self, name: &str, values: &[String]) -> Self {
        if !values.is_empty() {
            self.fields.push_str(&format!("{name}:\n"));
        }
        for value in values {
            self.fields.push_str(&format!("  - {}\n", quoted(value)));
        }
        self
    }

    /// The whole file.
    pub(crate) fn with(self, text: &str) -> String {
        let text = plain(text);
        if !self.fields.is_empty() {
            return format!("---\n{}---\n\n{text}", self.fields);
        }
        // A text that begins with a line would be read as fields.
        let before = if text.starts_with("---") { "\n" } else { "" };
        format!("{before}{text}")
    }
}

/// Splits a file into the paths of its fields, and its text. `None` for the paths when Claude Code would
/// not read the file, because its fields are broken.
pub(crate) fn split_rule(file: &str) -> (Option<Vec<String>>, &str) {
    let file = file.trim_start_matches('\u{feff}');
    let begin = file
        .strip_prefix("---\n")
        .or_else(|| file.strip_prefix("---\r\n"));
    let Some(rest) = begin else {
        return (Some(vec![]), file);
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return (paths_in(&rest[..at]), &rest[at + line.len()..]);
        }
        at += line.len();
    }
    (Some(vec![]), file)
}

/// The field `paths`: a value, a list in brackets, or a list with a line for each.
fn paths_in(fields: &str) -> Option<Vec<String>> {
    let mut lines = fields.lines().skip_while(|l| !l.starts_with("paths:"));
    let Some(first) = lines.next() else {
        return Some(vec![]);
    };
    let first = first["paths:".len()..].trim();
    if first.is_empty() {
        let below = lines.take_while(|l| l.trim_start().starts_with("- ") || l.trim().is_empty());
        let values = below.filter_map(|l| l.trim_start().strip_prefix("- "));
        return values.map(unquoted).collect();
    }
    match first.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
        Some(list) => list.split(',').map(unquoted).collect(),
        // A list in brackets that goes on in the next line is seldom, and not read here.
        None if first.starts_with('[') => None,
        None => first.split(',').map(unquoted).collect(),
    }
}

/// A value without its quotes. Without quotes a `*` at the beginning means something else in YAML, and
/// Claude Code then skips the file.
fn unquoted(value: &str) -> Option<String> {
    let value = value.trim();
    if value.starts_with('"') {
        return serde_json::from_str(value).ok();
    }
    if let Some(inner) = value.strip_prefix('\'') {
        return inner.strip_suffix('\'').map(str::to_owned);
    }
    Some(value.to_owned())
}

/// A value in quotes. What JSON quotes, YAML reads the same way.
fn quoted(value: &str) -> String {
    Value::from(value).to_string()
}

/// A text with the same line ends everywhere, and one at its end.
pub(crate) fn plain(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    format!("{}\n", text.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_cannot_break_out_of_their_field() {
        let file = Form::new()
            .field("description", "Use it: \"always\"\nname: other # no")
            .field("model", "")
            .list("tools", &["Read".into(), "Bash(git log:*)".into()])
            .list("skills", &[])
            .with("Go.\r\nNow.\n\n");
        let expected = concat!(
            "---\n",
            "description: \"Use it: \\\"always\\\"\\nname: other # no\"\n",
            "tools:\n  - \"Read\"\n  - \"Bash(git log:*)\"\n",
            "---\n\nGo.\nNow.\n",
        );
        assert_eq!(file, expected);
    }

    #[test]
    fn the_paths_of_a_rule_are_found() {
        let two = Some(vec!["src/**".to_owned(), "a b".to_owned()]);
        for fields in [
            "name: x\npaths:\n  - \"src/**\"\n  - 'a b'\nother: 1\n",
            "paths: [\"src/**\", a b]\n",
            "paths: src/**, a b\n",
        ] {
            let file = format!("---\n{fields}---\n\nText.\n");
            assert_eq!(split_rule(&file), (two.clone(), "\nText.\n"), "{fields}");
        }
        assert_eq!(split_rule("Text.\n---\n"), (Some(vec![]), "Text.\n---\n"));
        assert_eq!(split_rule("---\nname: x\n---\nT"), (Some(vec![]), "T"));
        assert_eq!(split_rule("---\npaths: [\n---\nT").0, None);
    }

    #[test]
    fn a_text_that_looks_like_fields_stays_a_text() {
        let text = "---\npaths: [\"never/**\"]\n---\nBe kind.";
        assert_eq!(Form::new().with(text), format!("\n{text}\n"));
        assert_eq!(Form::new().with("Be kind."), "Be kind.\n");
    }
}
