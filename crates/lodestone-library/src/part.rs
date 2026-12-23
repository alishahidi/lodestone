//! Lodestone's part of a file that belongs to the project, such as `CLAUDE.md`. It stands between two
//! comments on lines of their own, which Claude Code does not give to the model (decision D57).

use crate::json::line_end;

const BEGIN: &str = "<!-- lodestone:begin. Written from the library. Change it there. -->";
const END: &str = "<!-- lodestone:end -->";
/// How the lines begin, also when somebody changed the words after it.
const BEGINS: &str = "<!-- lodestone:begin";
const ENDS: &str = "<!-- lodestone:end";

/// A file with, or without, a part of Lodestone.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Parted<'a> {
    before: &'a str,
    /// What stands between the comments.
    pub(crate) part: Option<&'a str>,
    after: &'a str,
}

impl<'a> Parted<'a> {
    /// Finds the part. Refuses a file where nobody can say what belongs to it.
    pub(crate) fn new(text: &'a str) -> Result<Self, String> {
        let mut marks = Vec::new();
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            let start = line.trim_start();
            if start.starts_with(BEGINS) || start.starts_with(ENDS) {
                // Whatever somebody wrote behind the comment would be lost.
                if start
                    .split_once("-->")
                    .is_some_and(|(_, rest)| !rest.trim().is_empty())
                {
                    return Err("There is text behind one of the comments around Lodestone's part. Put it on a line of its own.".into());
                }
                marks.push((start.starts_with(BEGINS), at, at + line.len()));
            }
            at += line.len();
        }
        match marks[..] {
            [] => Ok(Self {
                before: text,
                part: None,
                after: "",
            }),
            [(true, start, inside), (false, end, after)] => Ok(Self {
                before: &text[..start],
                part: Some(&text[inside..end]),
                after: &text[after..],
            }),
            _ => Err("The comments around Lodestone's part are not one pair any more. Take them out, or put them right.".into()),
        }
    }

    /// The lines of the project that say something.
    pub(crate) fn own_lines(&self) -> usize {
        let lines = self.before.lines().chain(self.after.lines());
        lines.filter(|l| !l.trim().is_empty()).count()
    }

    /// The project's own text.
    pub(crate) fn own(&self) -> String {
        format!("{}{}", self.before, self.after)
    }

    /// The file with another part, or with none. `None` when nothing is left of it.
    pub(crate) fn with(&self, part: Option<&str>) -> Option<String> {
        let Some(part) = part else {
            // The empty line before the part came with it.
            let before = self.before.strip_suffix("\r\n");
            let before = before.or_else(|| self.before.strip_suffix('\n'));
            let is_ours = self.after.is_empty();
            let left = match (self.part, before) {
                (Some(_), Some(before)) if is_ours => before.to_owned(),
                _ => self.own(),
            };
            return (!left.trim().is_empty()).then_some(left);
        };
        // The project says the same already, such as after its own file was taken into the library. Twice
        // would only cost the agents time.
        if let Some((before, after)) = self.around(part) {
            let there = Self {
                before,
                part: Some(""),
                after,
            };
            return there.with(Some(part));
        }
        let end = line_end(self.before);
        let part = part.replace("\r\n", "\n").replace('\n', end);
        let block = format!("{BEGIN}{end}{part}{END}{end}");
        let gap = match (self.part, self.before) {
            (Some(_), _) => String::new(),
            (None, before) if before.trim().is_empty() => return Some(block),
            (None, before) if before.ends_with('\n') => end.to_owned(),
            (None, _) => end.repeat(2),
        };
        Some(format!("{}{gap}{block}{}", self.before, self.after))
    }

    /// The project's own text before and after these lines, when it has them already.
    fn around(&self, part: &str) -> Option<(&'a str, &'a str)> {
        let wanted: Vec<&str> = part.trim_end().lines().map(str::trim_end).collect();
        if self.part.is_some() || wanted.is_empty() {
            return None;
        }
        let mut ends = vec![0];
        let mut lines = Vec::new();
        for line in self.before.split_inclusive('\n') {
            ends.push(ends.last().unwrap_or(&0) + line.len());
            lines.push(line.trim_end());
        }
        let at = lines.windows(wanted.len()).position(|w| w == wanted)?;
        let (start, end) = (ends[at], ends[at + wanted.len()]);
        Some((&self.before[..start], &self.before[end..]))
    }
}

/// A project's file without these texts, when it has several items' texts already, one here and one there.
/// `None` when that is not so, or when the part of Lodestone is there.
pub(crate) fn without_texts(file: &str, texts: &[String]) -> Option<String> {
    let whole = Parted::new(file).ok().filter(|p| p.part.is_none())?;
    if texts.len() < 2 || whole.around(&texts.join("\n")).is_some() {
        return None;
    }
    let mut left = file.to_owned();
    for text in texts {
        let parted = Parted::new(&left).ok()?;
        if let Some((before, after)) = parted.around(text) {
            left = format!("{before}{after}");
        }
    }
    (left != file).then_some(left)
}

/// Whether a text would be taken for one of the comments.
pub(crate) fn has_mark(text: &str) -> bool {
    let is_mark = |l: &str| l.trim_start().starts_with(BEGINS) || l.trim_start().starts_with(ENDS);
    text.lines().any(is_mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(text: &str, part: Option<&str>) -> Option<String> {
        Parted::new(text).unwrap().with(part)
    }

    #[test]
    fn a_part_comes_and_goes_and_the_rest_stays() {
        for own in ["# Mine\n", "# Mine\n\n\n", "# Mine\r\n- a\r\n"] {
            let file = with(own, Some("One.\nTwo.\n")).unwrap();
            assert!(file.starts_with(own), "{file}");
            let parted = Parted::new(&file).unwrap();
            assert_eq!(parted.part.unwrap().replace('\r', ""), "One.\nTwo.\n");
            assert_eq!(file.contains('\r'), own.contains('\r'));
            assert_eq!(parted.own_lines(), own.trim().lines().count());
            assert_eq!(with(&file, None).as_deref(), Some(own));
            // Another part takes the same place.
            let more = format!("{file}After.\n");
            let changed = with(&more, Some("Three.\n")).unwrap();
            assert!(changed.ends_with("-->\r\nAfter.\n") || changed.ends_with("-->\nAfter.\n"));
            assert!(!changed.contains("One."));
        }
        assert!(with("no end", Some("One.\n"))
            .unwrap()
            .starts_with("no end\n\n<!--"));
    }

    #[test]
    fn what_the_project_says_already_is_not_said_twice() {
        for own in [
            "# Mine\nOne.\nTwo.\nAfter.\n",
            "One.\r\nTwo.",
            "\nOne.\nTwo. \n\n",
        ] {
            let file = with(own, Some("One.\nTwo.\n")).unwrap();
            assert_eq!(file.matches("Two.").count(), 1, "{file}");
            assert!(Parted::new(&file).unwrap().part.is_some());
            assert_eq!(with(&file, Some("One.\nTwo.\n")).unwrap(), file);
        }
        // Only whole lines, and all of them.
        for own in [
            "One.\nTwo. And more.\n",
            "One.\n\nTwo.\n",
            "Not One.\nTwo.\n",
        ] {
            let file = with(own, Some("One.\nTwo.\n")).unwrap();
            assert!(file.starts_with(own), "{file}");
        }
    }

    #[test]
    fn a_file_with_nothing_else_goes_with_its_part() {
        let file = with("", Some("One.\n")).unwrap();
        assert!(file.starts_with("<!-- lodestone:begin"));
        assert_eq!(with(&file, None), None);
    }

    #[test]
    fn broken_marks_are_not_guessed() {
        let file = with("Mine.\n", Some("One.\n")).unwrap();
        for broken in [
            file.replace("lodestone:end", "x"),
            file.repeat(2),
            "<!-- lodestone:end -->\n<!-- lodestone:begin -->\n".into(),
        ] {
            assert!(Parted::new(&broken).is_err(), "{broken}");
        }
        // The words after the name do not count.
        let other = file.replace("Written from the library.", "");
        assert!(Parted::new(&other).unwrap().part.is_some());
    }
}
