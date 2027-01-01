//! What a planning run must answer: the JSON Schema it is given, and how its answer is read.
//!
//! The schema fixes the shape only. The rules it cannot express, or that not every version of
//! Claude Code may enforce, are in [`lodestone_domain::plan::check`] and in the descriptions the
//! model reads.

use lodestone_domain::changes::answer::ChangeSetAnswer;
use lodestone_domain::code::{check_lines, check_notes, LinesAnswer, NotesAnswer};
use lodestone_domain::conflicts::{check_explained, ExplainedAnswer};
use lodestone_domain::design::{check_design, DesignAnswer};
use lodestone_domain::facts::{check_rules, RulesAnswer};
use lodestone_domain::inbox::answer::{AlignmentAnswer, ProposalsAnswer};
use lodestone_domain::plan::check::{check_documents, check_questions, check_roadmap, check_size};
use lodestone_domain::plan::{DocumentsAnswer, QuestionsAnswer, Roadmap, SizeAnswer};
use lodestone_domain::purposes::PurposesAnswer;
use lodestone_domain::research::{check_reply, check_research, ReplyAnswer, ResearchAnswer};
use lodestone_domain::understand::{check_understood, Given, Understood};
use lodestone_domain::verify::{check_review, ReviewAnswer};
use lodestone_domain::walk::{check_safety, BroughtFile, SafetyAnswer};
use lodestone_domain::watch::WatchAnswer;
use lodestone_domain::GitWords;
use lodestone_domain::JobSize;
use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;

/// An answer that cannot be used, with every reason that was found.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("The plan has problems:\n- {}", .reasons.join("\n- "))]
pub struct Rejected {
    /// Readable reasons, for the user and for the model that corrects the answer.
    pub reasons: Vec<String>,
}

/// JSON Schema of [`SizeAnswer`].
pub fn size_schema() -> String {
    schema_of::<SizeAnswer>()
}

/// JSON Schema of [`QuestionsAnswer`].
pub fn questions_schema() -> String {
    schema_of::<QuestionsAnswer>()
}

/// JSON Schema of [`DocumentsAnswer`].
pub fn documents_schema() -> String {
    schema_of::<DocumentsAnswer>()
}

/// JSON Schema of [`Roadmap`].
pub fn roadmap_schema() -> String {
    schema_of::<Roadmap>()
}

/// JSON Schema of [`ReviewAnswer`].
pub fn review_schema() -> String {
    schema_of::<ReviewAnswer>()
}

/// JSON Schema of [`PurposesAnswer`].
pub fn purposes_schema() -> String {
    schema_of::<PurposesAnswer>()
}

/// JSON Schema of [`GitWords`].
pub fn git_words_schema() -> String {
    schema_of::<GitWords>()
}

/// Reads words for git.
pub fn read_git_words(json: &str) -> Result<GitWords, Rejected> {
    read(json, |words: &GitWords| {
        match words.title.trim().is_empty() {
            true => vec!["The title is empty.".to_owned()],
            false => vec![],
        }
    })
}

/// JSON Schema of [`Understood`].
pub fn understood_schema() -> String {
    schema_of::<Understood>()
}

/// Reads and checks what a request asks for, with the user's `correction` of the answer before. `given` is what there is to
/// choose from.
pub fn read_understood(
    json: &str,
    request: &str,
    correction: &str,
    given: &Given,
) -> Result<Understood, Rejected> {
    let read = read(json, |answer: &Understood| {
        check_understood(&answer.clone().tidy(), request, correction, given)
    });
    read.map(|answer| answer.tidy().only(given))
}

/// JSON Schema of [`ReplyAnswer`].
pub fn reply_schema() -> String {
    schema_of::<ReplyAnswer>()
}

/// Reads and checks the answer to a request that changes nothing.
pub fn read_reply(json: &str) -> Result<ReplyAnswer, Rejected> {
    read(json, check_reply)
}

/// JSON Schema of [`SafetyAnswer`].
pub fn safety_schema() -> String {
    schema_of::<SafetyAnswer>()
}

/// Reads and checks what was said about a merge that changes `files`.
pub fn read_safety(json: &str, files: &[BroughtFile]) -> Result<SafetyAnswer, Rejected> {
    read(json, |answer| check_safety(answer, files))
}

/// JSON Schema of [`ExplainedAnswer`].
pub fn explained_schema() -> String {
    schema_of::<ExplainedAnswer>()
}

/// Reads and checks what was said about `count` places of a merge.
pub fn read_explained(json: &str, count: usize) -> Result<ExplainedAnswer, Rejected> {
    read(json, |answer| check_explained(answer, count))
}

/// JSON Schema of [`RulesAnswer`].
pub fn rules_schema() -> String {
    schema_of::<RulesAnswer>()
}

/// Reads and checks the rules that were found in `files`, which are paths and texts.
pub fn read_rules(json: &str, files: &[(String, String)]) -> Result<RulesAnswer, Rejected> {
    read(json, |answer| check_rules(answer, files))
}

/// JSON Schema of [`LinesAnswer`].
pub fn lines_schema() -> String {
    schema_of::<LinesAnswer>()
}

/// Reads the lines that take the place of others.
pub fn read_lines(json: &str) -> Result<LinesAnswer, Rejected> {
    read(json, check_lines)
}

/// JSON Schema of [`NotesAnswer`].
pub fn notes_schema() -> String {
    schema_of::<NotesAnswer>()
}

/// Reads and checks the notes on a change of `files`, which are paths and how many lines each has.
pub fn read_notes(json: &str, files: &[(String, u32)]) -> Result<NotesAnswer, Rejected> {
    read(json, |answer| check_notes(answer, files))
}

/// JSON Schema of [`WatchAnswer`].
pub fn watch_schema() -> String {
    schema_of::<WatchAnswer>()
}

/// JSON Schema of [`ProposalsAnswer`].
pub fn proposals_schema() -> String {
    schema_of::<ProposalsAnswer>()
}

/// Reads the proposals for what was dropped. Whether each of them can be used is for the caller, who knows
/// the material and the library.
pub fn read_proposals(json: &str) -> Result<ProposalsAnswer, Rejected> {
    read(json, |_| Vec::<String>::new())
}

/// JSON Schema of [`AlignmentAnswer`].
pub fn alignment_schema() -> String {
    schema_of::<AlignmentAnswer>()
}

/// Reads the proposals for the library itself, like [`read_proposals`].
pub fn read_alignment(json: &str) -> Result<AlignmentAnswer, Rejected> {
    read(json, |_| Vec::<String>::new())
}

/// JSON Schema of [`ChangeSetAnswer`].
pub fn change_set_schema() -> String {
    schema_of::<ChangeSetAnswer>()
}

/// Reads how a change in several projects was planned. Whether it can be used is for the caller, who knows the projects.
pub fn read_change_set(json: &str) -> Result<ChangeSetAnswer, Rejected> {
    read(json, |_| Vec::<String>::new())
}

/// JSON Schema of [`ResearchAnswer`].
pub fn research_schema() -> String {
    schema_of::<ResearchAnswer>()
}

/// Reads and checks what a research run found out.
pub fn read_research(json: &str) -> Result<ResearchAnswer, Rejected> {
    read(json, check_research)
}

/// JSON Schema of [`DesignAnswer`].
pub fn design_schema() -> String {
    schema_of::<DesignAnswer>()
}

/// Reads and checks what a design review found.
pub fn read_design(json: &str) -> Result<DesignAnswer, Rejected> {
    read(json, check_design)
}

/// Reads whether a session still works on its task.
pub fn read_watch(json: &str) -> Result<WatchAnswer, Rejected> {
    read(json, |_| Vec::<String>::new())
}

/// Reads what files are for. A file that is missing or not known is no reason to ask again: the
/// caller takes what it can use.
pub fn read_purposes(json: &str) -> Result<PurposesAnswer, Rejected> {
    read(json, |_| Vec::<String>::new())
}

/// Reads and checks how `count` acceptance criteria were judged.
pub fn read_review(json: &str, count: usize) -> Result<ReviewAnswer, Rejected> {
    read(json, |answer| check_review(answer, count))
}

/// Reads and checks how a request was sized.
pub fn read_size(json: &str) -> Result<SizeAnswer, Rejected> {
    read(json, check_size)
}

/// Reads and checks the questions asked before planning.
pub fn read_questions(json: &str) -> Result<QuestionsAnswer, Rejected> {
    read(json, check_questions)
}

/// Reads and checks the documents written for a request.
pub fn read_documents(json: &str) -> Result<DocumentsAnswer, Rejected> {
    read(json, check_documents)
}

/// Reads and checks a roadmap for a request of the given size.
pub fn read_roadmap(json: &str, size: JobSize) -> Result<Roadmap, Rejected> {
    read(json, |roadmap| check_roadmap(roadmap, size))
}

/// Claude Code gets the schema as one argument, so it has no references and no meta fields.
fn schema_of<T: JsonSchema>() -> String {
    let settings = SchemaSettings::draft07().with(|s| {
        s.inline_subschemas = true;
        s.meta_schema = None;
    });
    let schema = settings
        .with_transform(RecursiveTransform(make_plain))
        .into_generator()
        .into_root_schema_for::<T>();
    schema.to_value().to_string()
}

/// Leaves only what every validator knows, names in order, and descriptions without the line breaks of the code.
fn make_plain(schema: &mut Schema) {
    // `int64` and the like are not standard, and a strict validator refuses them.
    schema.remove("format");
    if let Some(only) = schema.remove("const") {
        schema.insert("enum".to_owned(), vec![only].into());
    }
    if let Some(names) = schema.get_mut("required").and_then(|r| r.as_array_mut()) {
        names.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    }
    if let Some(text) = schema.get("description").and_then(|d| d.as_str()) {
        let text = on_one_line(text);
        schema.insert("description".to_owned(), text.into());
    }
}

/// Each paragraph of a comment as one line.
fn on_one_line(comment: &str) -> String {
    let paragraphs = comment.trim().split("\n\n");
    let lines = paragraphs.map(|p| p.lines().map(str::trim).collect::<Vec<_>>().join(" "));
    lines.collect::<Vec<_>>().join("\n\n")
}

fn read<T: DeserializeOwned, P: ToString>(
    json: &str,
    check: impl FnOnce(&T) -> Vec<P>,
) -> Result<T, Rejected> {
    let answer = serde_json::from_str(json).map_err(|e| Rejected {
        reasons: vec![format!("The answer does not have the right form: {e}.")],
    })?;
    let problems = check(&answer);
    if problems.is_empty() {
        Ok(answer)
    } else {
        Err(Rejected {
            reasons: problems.iter().map(ToString::to_string).collect(),
        })
    }
}
