//! On which line something stands, so that the user can look it up.

/// Most names that are looked up in one file. A real one has far fewer, and the rest is named without its line.
const MAX_LOOKUPS: usize = 2_000;

/// Finds the lines of names in one file. It goes on from the last name, because they come in their order.
pub(crate) struct Lines<'a> {
    path: &'a str,
    text: &'a str,
    /// Where the last name was found, and on which line.
    at: usize,
    line: usize,
    lookups: usize,
}

impl<'a> Lines<'a> {
    pub(crate) fn new(path: &'a str, text: &'a str) -> Self {
        Self {
            path,
            text,
            at: 0,
            line: 1,
            lookups: 0,
        }
    }

    /// The file with the line of `name`, such as `src/api.ts:12`. Only the file when the name is not there word for word.
    pub(crate) fn place(&mut self, name: &str) -> String {
        self.lookups += 1;
        if self.lookups > MAX_LOOKUPS || name.is_empty() {
            return self.path.to_owned();
        }
        let found = self.from(self.at, name).or_else(|| {
            (self.at, self.line) = (0, 1);
            self.from(0, name)
        });
        let Some(at) = found else {
            return self.path.to_owned();
        };
        self.line += self.text[self.at..at].matches('\n').count();
        self.at = at;
        format!("{}:{}", self.path, self.line)
    }

    /// Where the name stands as a whole word: `money` is not in `money-extra`.
    fn from(&self, start: usize, name: &str) -> Option<usize> {
        let is_part = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
        let mut all = self.text[start..].match_indices(name);
        let found = all.find(|(at, _)| {
            let at = start + at;
            let before = self.text[..at].chars().next_back();
            let after = self.text[at + name.len()..].chars().next();
            !before.is_some_and(is_part) && !after.is_some_and(is_part)
        });
        found.map(|(at, _)| start + at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_on_its_line_in_any_order() {
        let mut lines = Lines::new("a.txt", "money-extra\nmoney\n\nrates é\ntax");
        let places = ["money", "tax", "rates", "gone", "money"].map(|name| lines.place(name));
        assert_eq!(
            places,
            ["a.txt:2", "a.txt:5", "a.txt:4", "a.txt", "a.txt:2"]
        );
    }
}
