//! Takes the comments out of a file: what stands there is not done, or not done any more.

use crate::walk::{ending, SOURCE};

/// How the comments of a file begin.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    /// `//` to the end of the line, and `/* */`.
    Slashes,
    /// `#` to the end of the line.
    Hash,
}

fn style_of(path: &str) -> Option<Style> {
    match ending(path) {
        "py" | "rb" | "yaml" | "yml" | "toml" | "ini" | "properties" | "conf" | "tfvars" => {
            Some(Style::Hash)
        }
        "gradle" => Some(Style::Slashes),
        end if SOURCE.contains(&end) => Some(Style::Slashes),
        _ => None,
    }
}

/// The text without its comments. What stands in quotes stays, also when it looks like one.
pub(crate) fn without_comments(path: &str, text: &str) -> String {
    let Some(style) = style_of(path) else {
        return text.to_owned();
    };
    let mut kept = String::with_capacity(text.len());
    let (mut at, mut before, mut quote) = (0, '\n', None);
    // When one `/*` has no end, no later one has it either.
    let mut can_end = true;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        if let Some(open) = quote {
            let escaped = rest[c.len_utf8()..].chars().next().filter(|_| c == '\\');
            if c == open || (c == '\n' && open != '`') {
                quote = None;
            }
            kept.push(c);
            kept.extend(escaped);
            at += c.len_utf8() + escaped.map_or(0, char::len_utf8);
            before = c;
            continue;
        }
        let is_line = match style {
            // The address after `https:` is no comment.
            Style::Slashes => rest.starts_with("//") && before != ':',
            Style::Hash => c == '#' && before.is_whitespace(),
        };
        let mut end = is_line.then(|| rest.find('\n').unwrap_or(rest.len()));
        if style == Style::Slashes && can_end && rest.starts_with("/*") {
            end = rest[2..].find("*/").map(|end| end + 4);
            can_end = end.is_some();
        }
        if let Some(end) = end {
            kept.push(' ');
            // What comes after it stays on its line.
            kept.extend(rest[..end].chars().filter(|c| *c == '\n'));
            before = ' ';
            at += end;
            continue;
        }
        if matches!(c, '"' | '\'' | '`') {
            quote = Some(c);
        }
        kept.push(c);
        before = c;
        at += c.len_utf8();
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_go_and_what_stands_in_quotes_stays() {
        let slashes = [
            ("a // b\nc", "a  \nc"),
            ("a /* b\n */ c", "a  \n c"),
            (
                "get('https://acme.example/x') // y",
                "get('https://acme.example/x')  ",
            ),
            ("<a>https://acme.example</a>", "<a>https://acme.example</a>"),
            (
                "glob('src/**/*.ts'); x('*/')",
                "glob('src/**/*.ts'); x('*/')",
            ),
            (r"x('it\'s // no') // é", r"x('it\'s // no')  "),
            ("a /* open", "a /* open"),
            // A quote that does not end is over with its line.
            ("Don't\n// b", "Don't\n "),
            ("`a\n// b`", "`a\n// b`"),
        ];
        for (text, kept) in slashes {
            assert_eq!(without_comments("a.ts", text), kept, "{text}");
        }
        let hash = "a: ../x#y # b\n# c\nd: '# e'";
        assert_eq!(without_comments("a.yaml", hash), "a: ../x#y  \n \nd: '# e'");
        // It is not known how these begin.
        assert_eq!(without_comments("a.json", "// a"), "// a");
    }
}
