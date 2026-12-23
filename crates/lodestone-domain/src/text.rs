//! Characters that nobody sees. A model reads them, and they can turn the words around that a person reads.

use serde_json::Value;

/// Whether a character shows nothing and changes what the others say: it turns the direction, or is a hidden copy of a
/// letter. The joiners stay: Persian and some emoji need them.
pub fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{200b}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        | '\u{e0000}'..='\u{e01ef}'
        // Letters that are only a gap.
        | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}' | '\u{2800}')
}

/// A text without the characters that nobody sees.
pub fn visible(text: &str) -> String {
    text.chars().filter(|c| !is_hidden(*c)).collect()
}

/// Takes them out of every text of a value, but not of the fields named in `keep`. Says whether there were any.
pub fn make_visible(value: &mut Value, keep: &[&str]) -> bool {
    match value {
        Value::String(text) => {
            let is_bad = text.contains(is_hidden);
            if is_bad {
                *text = visible(text);
            }
            is_bad
        }
        Value::Array(all) => {
            let clean = |bad, v| make_visible(v, keep) | bad;
            all.iter_mut().fold(false, clean)
        }
        Value::Object(all) => {
            let all = all
                .iter_mut()
                .filter(|(name, _)| !keep.contains(&name.as_str()));
            all.fold(false, |bad, (_, v)| make_visible(v, keep) | bad)
        }
        _ => false,
    }
}

/// A text of a stranger as one line for people: nothing hidden, no breaks, and at most `max` characters.
pub fn one_line(text: &str, max: usize) -> String {
    let text = visible(text).replace(char::is_control, " ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.chars().take(max).collect::<String>().trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_stranger_is_plain_and_short() {
        assert_eq!(one_line(" a\u{202e}\n\tb\u{7}c ", 20), "a b c");
        assert_eq!(one_line("éé éé", 3), "éé");
    }
}
