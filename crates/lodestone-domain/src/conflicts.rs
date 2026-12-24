//! A merge in which two sides changed the same lines: what is open, and what the user decides about it.

use serde::{Deserialize, Serialize};

/// Most characters of an explanation of one place.
const MAX_WORDS: usize = 600;

/// One place that two sides changed in different ways.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ConflictPlace {
    /// What both sides began with.
    pub base: String,
    /// What the branch has that gets the merge.
    pub ours: String,
    /// What the other branch has.
    pub theirs: String,
    /// False when the branch that gets the merge deleted the file.
    pub ours_is_there: bool,
    /// False when the other branch deleted the file.
    pub theirs_is_there: bool,
}

/// A part of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// Git joined it, or nobody changed it.
    Same(String),
    /// The user has to decide.
    Place(ConflictPlace),
}

/// A file that git could not join by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Conflict {
    /// Its path in the project.
    pub path: String,
    /// The whole file is the only place: one side deleted it, or it is no text.
    pub is_whole: bool,
    /// All of it, in order.
    pub parts: Vec<Part>,
}

impl Conflict {
    /// The places to decide, in order.
    pub fn places(&self) -> impl Iterator<Item = &ConflictPlace> {
        self.parts.iter().filter_map(|part| match part {
            Part::Place(place) => Some(place),
            Part::Same(_) => None,
        })
    }

    /// The file with what was picked for its places, in order.
    pub fn with(&self, picks: &[&Pick]) -> String {
        let mut picks = picks.iter();
        let parts = self.parts.iter().map(|part| match part {
            Part::Same(text) => text.clone(),
            Part::Place(place) => picks.next().map(|p| p.text(place)).unwrap_or_default(),
        });
        parts.collect()
    }
}

/// What the user takes for a place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    /// What the branch has that gets the merge.
    Ours,
    /// What the other branch has.
    Theirs,
    /// First the one, then the other.
    Both,
    /// This text.
    Own(String),
}

impl Pick {
    /// What stands in the file then.
    pub fn text(&self, place: &ConflictPlace) -> String {
        match self {
            Self::Ours => place.ours.clone(),
            Self::Theirs => place.theirs.clone(),
            Self::Both => with_end(&place.ours) + &place.theirs,
            // A line that follows must not stick to it.
            Self::Own(text) if place.ours.ends_with('\n') || place.theirs.ends_with('\n') => {
                with_end(text)
            }
            Self::Own(text) => text.clone(),
        }
    }
}

fn with_end(text: &str) -> String {
    match text.is_empty() || text.ends_with('\n') {
        true => text.to_owned(),
        false => format!("{text}\n"),
    }
}

/// What the user decided about one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Decision {
    /// The file.
    pub path: String,
    /// Which of its places, counted from 0.
    pub number: u32,
    /// What to take.
    pub pick: Pick,
}

/// What a model says about one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct Explained {
    /// The number of the place, as it was given.
    pub place: u32,
    /// What the branch that gets the merge wanted here, in one simple sentence.
    pub ours_wanted: String,
    /// What the other branch wanted here, in one simple sentence.
    pub theirs_wanted: String,
    /// Exactly the lines that should stand in this place, without conflict markers. Empty when no line should.
    pub text: String,
    /// Why, in one simple sentence. What the user must check, when it is not sure.
    pub why: String,
    /// True only when both wishes are clear and the lines keep both.
    pub is_sure: bool,
}

/// What a model says about the places of a merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExplainedAnswer {
    /// One entry for each place that was given.
    pub places: Vec<Explained>,
}

/// What is wrong with such an answer to `count` places. Empty when it can be used.
pub fn check_explained(answer: &ExplainedAnswer, count: usize) -> Vec<String> {
    let mut problems = Vec::new();
    for number in 0..count {
        let found = answer.places.iter().filter(|p| p.place as usize == number);
        if found.count() != 1 {
            problems.push(format!("Place {number} needs exactly one entry."));
        }
    }
    for place in &answer.places {
        let number = place.place;
        if number as usize >= count {
            problems.push(format!("There is no place {number}."));
        }
        let words = [&place.ours_wanted, &place.theirs_wanted, &place.why];
        if words.iter().any(|w| w.trim().is_empty()) {
            problems.push(format!("Place {number} has an empty sentence."));
        }
        if words.iter().any(|w| w.chars().count() > MAX_WORDS) {
            problems.push(format!("Place {number} has a sentence that is too long."));
        }
        let is_marker = |line: &str| {
            ["<<<<<<<", "|||||||", ">>>>>>>"]
                .iter()
                .any(|sign| line.starts_with(sign))
        };
        if place.text.lines().any(is_marker) {
            problems.push(format!("Place {number} still has conflict markers."));
        }
    }
    problems
}

/// A merge that waits for the user's decisions. Nothing of it is in a branch or a file yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MergeDraft {
    /// The branch that is brought in.
    pub from: String,
    /// The remote that has it, when it is not the one of this computer.
    pub remote: Option<String>,
    /// The branch that gets it.
    pub into: String,
    /// Where `into` ended when the merge began.
    pub ours: String,
    /// Where `from` ended.
    pub theirs: String,
    /// The files to decide.
    pub files: Vec<Conflict>,
    /// What was decided so far.
    pub decisions: Vec<Decision>,
    /// What a model said, by the number of the place in the whole merge.
    pub explained: Vec<Explained>,
}

impl MergeDraft {
    /// Whether everything is decided.
    pub fn is_decided(&self) -> bool {
        self.files.iter().all(|file| {
            (0..file.places().count()).all(|number| {
                let mut all = self.decisions.iter();
                all.any(|d| d.path == file.path && d.number as usize == number)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_put_together_from_what_was_picked() {
        let place = ConflictPlace {
            ours: "a\n".into(),
            theirs: "b\n".into(),
            ours_is_there: true,
            theirs_is_there: true,
            ..ConflictPlace::default()
        };
        let file = Conflict {
            path: "rates.txt".into(),
            is_whole: false,
            parts: vec![
                Part::Same("first\n".into()),
                Part::Place(place.clone()),
                Part::Same("middle\n".into()),
                Part::Place(place),
                Part::Same("last\n".into()),
            ],
        };
        let own = Pick::Own("c".into());
        assert_eq!(
            file.with(&[&Pick::Both, &own]),
            "first\na\nb\nmiddle\nc\nlast\n"
        );
    }
}
