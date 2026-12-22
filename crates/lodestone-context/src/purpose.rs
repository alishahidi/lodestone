//! What a file is for, in one line, when the file says so itself.

use crate::secrets::mask;

/// Most characters of a purpose.
const MAX_PURPOSE: usize = 120;

/// Words of comments that say nothing about the file: licences, and notes for tools.
const NO_PURPOSE: [&str; 8] = [
    "copyright",
    "license",
    "licence",
    "spdx",
    "generated",
    "eslint",
    "@ts-",
    "coding:",
];

/// The first sentence of the comment that a file begins with, or the title of a Markdown file. Only
/// comments that are about the whole file count, as each language writes them.
pub fn own_purpose(path: &str, text: &str) -> Option<String> {
    let text = text.trim_start_matches('\u{feff}');
    let (_, ending) = path.rsplit_once('.')?;
    let said = match ending {
        "rs" => lines_after(text, "//!"),
        "go" => lines_after(text, "//").filter(|t| t.starts_with("Package ")),
        "py" | "pyi" => docstring(text),
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => block(text),
        "md" => title(text),
        _ => None,
    }?;
    let lower = said.to_lowercase();
    if NO_PURPOSE.iter().any(|word| lower.contains(word)) {
        return None;
    }
    one_line(first_sentence(&said))
}

/// A text as one line that fits on the map, and cannot end the part it stands in. `None` when nothing is
/// left.
pub fn one_line(text: &str) -> Option<String> {
    let visible = mask(text).replace(|c: char| c.is_control(), " ");
    let visible = visible.replace("</", "< /");
    let line = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    Some(match line.char_indices().nth(MAX_PURPOSE) {
        None => line,
        Some((end, _)) => format!("{}...", line[..end].trim_end()),
    })
}

/// The first paragraph of the comment lines at the start of a text.
fn lines_after(text: &str, mark: &str) -> Option<String> {
    let lines = text.lines().skip_while(|line| line.trim().is_empty());
    let said = lines.map_while(|line| line.trim_start().strip_prefix(mark));
    paragraph(said)
}

/// The text at the start of a Python file, after comments such as `#!/usr/bin/env python`.
fn docstring(text: &str) -> Option<String> {
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        if !rest.starts_with('#') {
            break;
        }
        rest = rest.split_once('\n')?.1;
    }
    let mark = ["\"\"\"", "'''"]
        .into_iter()
        .find(|m| rest.starts_with(m))?;
    let (said, _) = rest[mark.len()..].split_once(mark)?;
    paragraph(said.trim_start().lines())
}

/// A `/** ... */` at the start. One that touches the code below it is about that code.
fn block(text: &str) -> Option<String> {
    let (said, after) = text.trim_start().strip_prefix("/**")?.split_once("*/")?;
    let mut after = after.lines();
    let alone = after.next()?.trim().is_empty() && after.next().is_none_or(|l| l.trim().is_empty());
    if !alone {
        return None;
    }
    let lines = said.trim_start().lines();
    let plain = lines.map(|line| line.trim_start().trim_start_matches('*').trim_start());
    paragraph(plain.map(|line| {
        let tags = ["@fileoverview", "@file"];
        let tag = tags.iter().find_map(|tag| line.strip_prefix(tag));
        tag.unwrap_or(line)
    }))
}

fn title(text: &str) -> Option<String> {
    let first = text.lines().find(|line| !line.trim().is_empty())?;
    Some(first.strip_prefix("# ")?.to_owned())
}

/// The lines up to the first empty one.
fn paragraph<'a>(lines: impl Iterator<Item = &'a str>) -> Option<String> {
    let said: Vec<_> = lines
        .map(str::trim)
        .take_while(|line| !line.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join(" "))
}

fn first_sentence(text: &str) -> &str {
    let end = text.match_indices(". ").map(|(at, _)| at + 1);
    // "e.g. this" does not end a sentence.
    let whole = |end: &usize| !text[..*end].ends_with("e.g.") && !text[..*end].ends_with("i.e.");
    end.into_iter().find(whole).map_or(text, |end| &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_can_say_itself_what_it_is_for() {
        for (path, text, purpose) in [
            (
                "a.rs",
                "//! Adds up invoices, e.g. in\n//! dollars. Then more.\n//!\n//! Details.\nfn a() {}",
                "Adds up invoices, e.g. in dollars.",
            ),
            (
                "a.py",
                "#!/usr/bin/env python\n# x\n\"\"\"Adds up invoices.\n\nMore.\n\"\"\"\n",
                "Adds up invoices.",
            ),
            ("a.go", "// Package billing adds up.\npackage billing", "Package billing adds up."),
            (
                "a.ts",
                "/**\n * @file Adds up\n * invoices.\n */\n\nimport a from 'a';",
                "Adds up invoices.",
            ),
            ("docs/a.md", "\n# Billing rules\n\nText.", "Billing rules"),
        ] {
            assert_eq!(own_purpose(path, text).as_deref(), Some(purpose), "{path}");
        }
    }

    #[test]
    fn a_comment_about_something_else_does_not_count() {
        for (path, text) in [
            ("a.rs", "// Copyright Acme\nfn a() {}"),
            ("a.rs", "//! Licensed under the MIT license.\n"),
            ("a.rs", "/// Adds.\nfn a() {}"),
            ("a.go", "// Adds.\nfunc A() {}"),
            ("a.py", "import os\n\"\"\"Late.\"\"\""),
            ("a.py", "\"\"\"Never ends"),
            ("a.ts", "/** Adds. */\nexport function add() {}"),
            ("a.ts", "/** Adds. */"),
            ("a.md", "Text first.\n# Title"),
            ("a.txt", "# Title"),
            ("a.rs", ""),
        ] {
            assert_eq!(own_purpose(path, text), None, "{path}: {text}");
        }
    }

    #[test]
    fn a_purpose_is_one_short_line() {
        assert_eq!(one_line(" a\n b\t\u{7}c ").as_deref(), Some("a b c"));
        assert_eq!(one_line(" \n"), None);
        let long = one_line(&"é".repeat(500)).unwrap();
        assert_eq!(long.chars().count(), 123);
    }
}
