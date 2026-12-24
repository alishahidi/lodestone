//! Pure checks on a plan. Each returns every problem it finds, so one correction can fix all.

use std::collections::HashMap;

use super::{
    DocumentsAnswer, PlannedMilestone, PlannedTask, Question, QuestionsAnswer, Roadmap, SizeAnswer,
};
use crate::enums::JobSize;
use crate::research::{has_tag, RESEARCH_TAG};
use crate::scope::{is_reserved, Scope};

/// Most reasons shown for a size.
pub const MAX_REASONS: usize = 5;

/// Most questions asked before planning.
pub const MAX_QUESTIONS: usize = 5;

/// Most characters in the title of a milestone or task. A task's title becomes its commit message.
pub const MAX_TITLE: usize = 100;

/// Something wrong with a plan. The text is for the user and for the model that corrects it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanProblem {
    /// A required text is empty.
    #[error("{place} has no {field}.")]
    Missing {
        /// Where, e.g. `Task T3`.
        place: String,
        /// What is empty.
        field: &'static str,
    },
    /// A document that does not say what it is.
    #[error("{document} does not start with a title line, such as \"# Rules\".")]
    NoTitle {
        /// The document's file name.
        document: &'static str,
    },
    /// A list is too short or too long.
    #[error("{place} has {found} {what}; it needs {needed}.")]
    Count {
        /// Where.
        place: String,
        /// How many there are.
        found: usize,
        /// What is counted.
        what: &'static str,
        /// What is allowed, in words.
        needed: &'static str,
    },
    /// An estimate is zero or negative.
    #[error("{place} has an estimate of {found} tokens; it must be more than 0.")]
    EstimateNotPositive {
        /// Where.
        place: String,
        /// The estimate.
        found: i64,
    },
    /// An estimate is not the sum of its parts.
    #[error("{place} says {stated} tokens, but its {parts} add up to {sum}.")]
    EstimateSum {
        /// Where.
        place: String,
        /// `tasks` or `milestones`.
        parts: &'static str,
        /// The number in the plan.
        stated: i64,
        /// The real sum.
        sum: i64,
    },
    /// A bigger size is estimated to cost less than a smaller one.
    #[error("The estimate for {bigger} is lower than the one for {smaller}.")]
    EstimateOrder {
        /// The smaller size.
        smaller: JobSize,
        /// The bigger size.
        bigger: JobSize,
    },
    /// The default answer is not one of the options.
    #[error("Question {number} has the default \"{default}\", which is not one of its options.")]
    DefaultNotAnOption {
        /// Position, from 1.
        number: usize,
        /// The default.
        default: String,
    },
    /// The same option is offered twice.
    #[error("Question {number} offers \"{option}\" more than once.")]
    SameOption {
        /// Position, from 1.
        number: usize,
        /// The option.
        option: String,
    },
    /// Two tasks share an id.
    #[error("The id {id} is used by more than one task.")]
    SameId {
        /// The id.
        id: String,
    },
    /// A dependency that is not in the plan.
    #[error("Task {task} depends on {missing}, which is not in the plan.")]
    UnknownDependency {
        /// The task.
        task: String,
        /// The unknown id.
        missing: String,
    },
    /// Tasks that wait for each other.
    #[error("These tasks wait for each other: {}.", .path.join(" -> "))]
    Cycle {
        /// The circle; the first id is repeated at the end.
        path: Vec<String>,
    },
    /// A title that does not fit on a line of the board or a commit.
    #[error("{place} has a title that is not one line of at most {MAX_TITLE} characters.")]
    Title {
        /// Where.
        place: String,
    },
    /// A path that no tool would read as it is meant.
    #[error("Task {task} has the path \"{path}\"; a path has no spaces around it, no empty parts, and no \"!\" in front.")]
    PathMalformed {
        /// The task.
        task: String,
        /// The path.
        path: String,
    },
    /// A glob that cannot be read.
    #[error("Task {task} has the path \"{path}\", which is not a valid glob: {reason}.")]
    GlobBroken {
        /// The task.
        task: String,
        /// The glob.
        path: String,
        /// What is wrong with it.
        reason: String,
    },
    /// Git's own files, or Lodestone's.
    #[error("Task {task} has the path \"{path}\"; .git and .lodestone are not for tasks.")]
    PathReserved {
        /// The task.
        task: String,
        /// The path.
        path: String,
    },
    /// A path that does not stay inside the project.
    #[error("Task {task} has the path \"{path}\"; paths are relative to the project, with \"/\" and without \"..\".")]
    PathOutside {
        /// The task.
        task: String,
        /// The path.
        path: String,
    },
    /// A scope that allows every file.
    #[error(
        "Task {task} may edit the whole project (\"{path}\"); name the folders or files it needs."
    )]
    ScopeTooWide {
        /// The task.
        task: String,
        /// The glob.
        path: String,
    },
}

/// Checks how a request was sized.
pub fn check_size(answer: &SizeAnswer) -> Vec<PlanProblem> {
    let mut problems = Vec::new();
    let place = "The size";
    check_texts(
        &mut problems,
        place,
        &answer.reasons,
        ["reasons", "text in one of its reasons"],
    );
    if answer.reasons.len() > MAX_REASONS {
        problems.push(PlanProblem::Count {
            place: place.into(),
            found: answer.reasons.len(),
            what: "reasons",
            needed: "1 to 5",
        });
    }
    let e = answer.token_estimates;
    let by_size = [
        (JobSize::Small, e.small),
        (JobSize::Medium, e.medium),
        (JobSize::Large, e.large),
    ];
    for (size, tokens) in by_size {
        check_positive(&mut problems, &format!("The size {size}"), tokens);
    }
    for pair in by_size.windows(2) {
        if pair[1].1 < pair[0].1 {
            problems.push(PlanProblem::EstimateOrder {
                smaller: pair[0].0,
                bigger: pair[1].0,
            });
        }
    }
    problems
}

/// Checks the questions asked before planning.
pub fn check_questions(answer: &QuestionsAnswer) -> Vec<PlanProblem> {
    let mut problems = Vec::new();
    if answer.questions.len() > MAX_QUESTIONS {
        problems.push(PlanProblem::Count {
            place: "The list".into(),
            found: answer.questions.len(),
            what: "questions",
            needed: "at most 5",
        });
    }
    for (i, question) in answer.questions.iter().enumerate() {
        check_question(&mut problems, i + 1, question);
    }
    problems
}

/// Checks the documents written for a request.
pub fn check_documents(answer: &DocumentsAnswer) -> Vec<PlanProblem> {
    let mut problems = Vec::new();
    for (document, text) in [
        ("RULES.md", &answer.rules),
        ("PRD.md", &answer.prd),
        ("ARCHITECTURE.md", &answer.architecture),
    ] {
        let mut lines = text.trim_start().lines();
        let title = lines.next().and_then(|line| line.strip_prefix("# "));
        if title.is_none_or(|title| title.trim().is_empty()) {
            problems.push(PlanProblem::NoTitle { document });
        } else {
            check_text(&mut problems, document, "text", &lines.collect::<String>());
        }
    }
    problems
}

fn check_question(problems: &mut Vec<PlanProblem>, number: usize, q: &Question) {
    let place = format!("Question {number}");
    check_text(problems, &place, "text", &q.question);
    check_texts(
        problems,
        &place,
        &q.options,
        ["options", "text in one of its options"],
    );
    if !(2..=4).contains(&q.options.len()) {
        problems.push(PlanProblem::Count {
            place,
            found: q.options.len(),
            what: "options",
            needed: "2 to 4",
        });
    }
    for option in repeated(q.options.iter().map(String::as_str)) {
        problems.push(PlanProblem::SameOption {
            number,
            option: option.into(),
        });
    }
    if !q.options.contains(&q.default_option) {
        problems.push(PlanProblem::DefaultNotAnOption {
            number,
            default: q.default_option.clone(),
        });
    }
}

/// Checks a roadmap written for a request of the given size.
pub fn check_roadmap(roadmap: &Roadmap, size: JobSize) -> Vec<PlanProblem> {
    let mut problems = Vec::new();
    for (i, milestone) in roadmap.milestones.iter().enumerate() {
        check_milestone(&mut problems, i + 1, milestone);
    }
    check_task_count(&mut problems, roadmap.tasks().count(), size);
    check_dependencies(&mut problems, roadmap);
    check_sum(
        &mut problems,
        "The plan",
        "milestones",
        roadmap.token_estimate,
        roadmap.milestones.iter().map(|m| m.token_estimate),
    );
    problems
}

fn check_milestone(problems: &mut Vec<PlanProblem>, number: usize, m: &PlannedMilestone) {
    let place = format!("Milestone {number}");
    check_title(problems, &place, &m.title);
    check_text(problems, &place, "goal", &m.goal);
    if m.tasks.is_empty() {
        problems.push(PlanProblem::Missing {
            place: place.clone(),
            field: "tasks",
        });
    }
    for task in &m.tasks {
        check_task(problems, task);
    }
    check_sum(
        problems,
        &place,
        "tasks",
        m.token_estimate,
        m.tasks.iter().map(|t| t.token_estimate),
    );
}

/// Checks one task that a person wrote or changed. What it depends on is not looked at.
pub fn check_one(task: &PlannedTask) -> Vec<PlanProblem> {
    let mut problems = Vec::new();
    check_task(&mut problems, task);
    problems
}

pub(crate) fn check_task(problems: &mut Vec<PlanProblem>, t: &PlannedTask) {
    if t.id.trim().is_empty() {
        let place = format!("The task \"{}\"", t.title);
        check_text(problems, &place, "id", &t.id);
    }
    let place = format!("Task {}", t.id);
    check_title(problems, &place, &t.title);
    check_text(problems, &place, "description", &t.description);
    check_texts(
        problems,
        &place,
        &t.acceptance_criteria,
        [
            "acceptance criteria",
            "text in one of its acceptance criteria",
        ],
    );
    // Research changes nothing, so it needs no paths. Given ones must still be right.
    if !t.scope_paths.is_empty() || !has_tag(&t.tags, RESEARCH_TAG) {
        check_texts(
            problems,
            &place,
            &t.scope_paths,
            ["scope", "text in one of its scope paths"],
        );
    }
    // An empty scope path is reported above.
    let scope = t.scope_paths.iter().filter(|p| !p.trim().is_empty());
    problems.extend(
        scope
            .chain(&t.context_files)
            .filter_map(|path| path_problem(&t.id, path)),
    );
    // One problem for each path is enough.
    let fine = |p: &&String| path_problem(&t.id, p).is_none();
    for path in t.scope_paths.iter().filter(fine) {
        let (task, path) = (t.id.clone(), path.clone());
        if let Err(e) = Scope::new(std::slice::from_ref(&path)) {
            let reason = e.reason;
            problems.push(PlanProblem::GlobBroken { task, path, reason });
        } else if is_whole_project(&path) {
            problems.push(PlanProblem::ScopeTooWide { task, path });
        }
    }
    check_positive(problems, &place, t.token_estimate);
}

pub(crate) fn check_title(problems: &mut Vec<PlanProblem>, place: &str, title: &str) {
    check_text(problems, place, "title", title);
    if title.chars().count() > MAX_TITLE || title.contains(char::is_control) {
        problems.push(PlanProblem::Title {
            place: place.into(),
        });
    }
}

/// What is wrong with a path or glob, if anything.
fn path_problem(task: &str, path: &str) -> Option<PlanProblem> {
    let (task, path) = (task.to_owned(), path.to_owned());
    if leaves_project(&path) {
        return Some(PlanProblem::PathOutside { task, path });
    }
    let folder = path.strip_suffix('/').unwrap_or(&path);
    let malformed = path.trim() != path
        || path.starts_with('!')
        || path.contains(char::is_control)
        || folder.split('/').any(str::is_empty);
    if malformed {
        return Some(PlanProblem::PathMalformed { task, path });
    }
    if is_reserved(&path) {
        return Some(PlanProblem::PathReserved { task, path });
    }
    None
}

/// True for an absolute path, a home folder, a Windows path, and any path that goes up.
fn leaves_project(path: &str) -> bool {
    path.starts_with(['/', '~'])
        || path.contains('\\')
        || path.chars().nth(1) == Some(':')
        || path.split('/').any(|part| part == "..")
}

/// True when a glob that is otherwise fine names no folder, file or ending, such as `**/*`, `.` or `{**,src}`.
fn is_whole_project(glob: &str) -> bool {
    let mut left = without_sets(glob);
    // A group in braces names something only when each of its choices does. Inner groups first.
    while let Some(start) = left.rfind('{') {
        let Some(length) = left[start..].find('}') else {
            break;
        };
        let group = &left[start + 1..start + length];
        let name = if group.split(',').all(names_something) {
            "x"
        } else {
            ""
        };
        left.replace_range(start..=start + length, name);
    }
    !names_something(&left)
}

fn names_something(glob: &str) -> bool {
    glob.contains(char::is_alphanumeric)
}

/// The glob without its sets of characters, such as `[a-z]`.
fn without_sets(glob: &str) -> String {
    let mut inside = false;
    glob.chars()
        .filter(|c| {
            inside = (inside || *c == '[') && *c != ']';
            !inside && *c != ']'
        })
        .collect()
}

fn check_task_count(problems: &mut Vec<PlanProblem>, found: usize, size: JobSize) {
    let (fits, needed) = match size {
        JobSize::Small => (found == 1, "exactly 1"),
        JobSize::Medium => ((3..=8).contains(&found), "3 to 8"),
        JobSize::Large => (true, "at least 1"),
    };
    let place = "The plan".to_owned();
    if found == 0 {
        problems.push(PlanProblem::Missing {
            place,
            field: "tasks",
        });
    } else if !fits {
        problems.push(PlanProblem::Count {
            place,
            found,
            what: "tasks",
            needed,
        });
    }
}

/// Ids are unique, every dependency exists, and no tasks wait for each other.
fn check_dependencies(problems: &mut Vec<PlanProblem>, roadmap: &Roadmap) {
    let tasks: Vec<&PlannedTask> = roadmap.tasks().collect();
    let ids = tasks.iter().map(|t| t.id.as_str());
    for id in repeated(ids.clone().filter(|id| !id.trim().is_empty())) {
        problems.push(PlanProblem::SameId { id: id.into() });
    }
    let position: HashMap<&str, usize> = ids.enumerate().map(|(i, id)| (id, i)).collect();
    let mut needs: Vec<Vec<usize>> = Vec::with_capacity(tasks.len());
    for task in &tasks {
        let mut known = Vec::new();
        for dep in &task.depends_on {
            match position.get(dep.as_str()) {
                Some(i) => known.push(*i),
                None => problems.push(PlanProblem::UnknownDependency {
                    task: task.id.clone(),
                    missing: dep.clone(),
                }),
            }
        }
        needs.push(known);
    }
    for circle in cycles(&needs) {
        problems.push(PlanProblem::Cycle {
            path: circle.into_iter().map(|i| tasks[i].id.clone()).collect(),
        });
    }
}

/// Finds circles in "task `i` needs tasks `needs[i]`", at least one in every group of tasks
/// that wait for each other. A depth-first walk with its own stack, so a long chain cannot
/// overflow the program's.
fn cycles(needs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut found = Vec::new();
    let mut seen = vec![false; needs.len()];
    // Where each task stands on the current path, if it does.
    let mut on_path: Vec<Option<usize>> = vec![None; needs.len()];
    for start in 0..needs.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        on_path[start] = Some(0);
        let mut path = vec![start];
        let mut next_need = vec![0];
        while let (Some(&task), Some(next)) = (path.last(), next_need.last_mut()) {
            let Some(&need) = needs[task].get(*next) else {
                on_path[task] = None;
                path.pop();
                next_need.pop();
                continue;
            };
            *next += 1;
            if let Some(from) = on_path[need] {
                let mut circle = path[from..].to_vec();
                circle.push(need);
                found.push(circle);
            } else if !seen[need] {
                seen[need] = true;
                on_path[need] = Some(path.len());
                path.push(need);
                next_need.push(0);
            }
        }
    }
    found
}

fn check_text(problems: &mut Vec<PlanProblem>, place: &str, field: &'static str, text: &str) {
    if text.trim().is_empty() {
        problems.push(PlanProblem::Missing {
            place: place.into(),
            field,
        });
    }
}

/// Checks a list that needs at least one text and no empty ones. `fields` names what is missing
/// in each case: everything, or one entry.
fn check_texts(
    problems: &mut Vec<PlanProblem>,
    place: &str,
    texts: &[String],
    fields: [&'static str; 2],
) {
    let empty = texts.iter().filter(|t| t.trim().is_empty()).count();
    let field = match empty {
        n if n == texts.len() => fields[0],
        0 => return,
        _ => fields[1],
    };
    problems.push(PlanProblem::Missing {
        place: place.into(),
        field,
    });
}

fn check_positive(problems: &mut Vec<PlanProblem>, place: &str, tokens: i64) {
    if tokens <= 0 {
        problems.push(PlanProblem::EstimateNotPositive {
            place: place.into(),
            found: tokens,
        });
    }
}

fn check_sum(
    problems: &mut Vec<PlanProblem>,
    place: &str,
    parts: &'static str,
    stated: i64,
    estimates: impl Iterator<Item = i64>,
) {
    let mut estimates = estimates.peekable();
    if estimates.peek().is_none() {
        return; // Reported as missing parts.
    }
    let sum = estimates.fold(0, i64::saturating_add);
    if sum != stated {
        problems.push(PlanProblem::EstimateSum {
            place: place.into(),
            parts,
            stated,
            sum,
        });
    }
}

/// Every value that occurs more than once, each named once.
fn repeated<'a>(values: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    values
        .filter(|v| {
            let n = count.entry(v).or_default();
            *n += 1;
            *n == 2
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::TaskSize;
    use crate::plan::SizeEstimates;

    fn task(id: &str, deps: &[&str]) -> PlannedTask {
        PlannedTask {
            id: id.into(),
            title: format!("Build {id}"),
            description: "Do it.".into(),
            tags: vec![],
            size: TaskSize::S,
            scope_paths: vec!["src/invoice/**".into()],
            context_files: vec!["src/main.rs".into()],
            acceptance_criteria: vec!["The tests pass.".into()],
            depends_on: deps.iter().map(|d| (*d).into()).collect(),
            token_estimate: 100,
        }
    }

    /// A correct plan with one milestone.
    fn plan(tasks: Vec<PlannedTask>) -> Roadmap {
        let token_estimate = 100 * tasks.len() as i64;
        Roadmap {
            token_estimate,
            milestones: vec![PlannedMilestone {
                title: "First".into(),
                goal: "It works.".into(),
                token_estimate,
                tasks,
            }],
        }
    }

    /// The problems of a large plan, as the user reads them.
    fn problems(roadmap: &Roadmap) -> Vec<String> {
        texts(check_roadmap(roadmap, JobSize::Large))
    }

    fn texts(problems: Vec<PlanProblem>) -> Vec<String> {
        problems.iter().map(ToString::to_string).collect()
    }

    /// The problems of a one-task plan after a change to its task.
    fn after(change: impl FnOnce(&mut PlannedTask)) -> Vec<String> {
        let mut t = task("T1", &[]);
        change(&mut t);
        problems(&plan(vec![t]))
    }

    #[test]
    fn a_good_plan_has_no_problems() {
        // T1 is needed twice and T4 comes together again: a diamond is not a circle.
        let good = plan(vec![
            task("T4", &["T2", "T3"]),
            task("T1", &[]),
            task("T2", &["T1"]),
            task("T3", &["T1"]),
        ]);
        assert_eq!(problems(&good), [""; 0]);
    }

    #[test]
    fn a_title_is_one_short_line() {
        for title in [
            "Fix\n\nSigned-off-by: x",
            "Fix\r",
            "Fix\u{1b}[2J",
            &"a".repeat(101),
        ] {
            let found = after(|t| t.title = title.into());
            assert!(found[0].contains("one line"), "{title:?}: {found:?}");
        }
        assert_eq!(after(|t| t.title = "ü".repeat(100)), [""; 0]);
        let mut p = plan(vec![task("T1", &[])]);
        p.milestones[0].title = "a\nb".into();
        assert!(problems(&p)[0].starts_with("Milestone 1"));
    }

    #[test]
    fn a_scope_names_something_and_stays_out_of_git() {
        let scope = |path: &str| after(|t| t.scope_paths = vec![path.into()]);
        for path in [
            "**/*.*",
            "*/**/?*",
            "{**,x}",
            "{src,{a,*}}",
            "[!.]*/**",
            " **",
            "src/** ",
            "!src/**",
            ".git/**",
            ".git/hooks/pre-commit",
            "a/.GIT/x",
            ".lodestone/**",
            "/etc/**",
            "a//b",
        ] {
            assert_eq!(scope(path).len(), 1, "{path}: {:?}", scope(path));
        }
        for path in [
            "**/*.rs",
            "src/**",
            "{src,tests}/**",
            "src/{a,*}/x.rs",
            "Makefile",
            ".gitignore",
            "./src/a.rs",
        ] {
            assert_eq!(scope(path), [""; 0], "{path}");
        }
        assert_eq!(after(|t| t.context_files = vec![String::new()]).len(), 1);
    }

    #[test]
    fn a_circle_is_shown_as_a_path() {
        let p = plan(vec![
            task("T1", &["T2"]),
            task("T2", &["T3"]),
            task("T3", &["T2"]),
        ]);
        assert_eq!(
            problems(&p),
            ["These tasks wait for each other: T2 -> T3 -> T2."]
        );
    }

    #[test]
    fn every_separate_circle_is_found() {
        let p = plan(vec![
            task("A", &["C", "B"]),
            task("B", &["A"]),
            task("C", &["D"]),
            task("D", &["C"]),
            task("S", &["S"]),
        ]);
        assert_eq!(
            problems(&p),
            [
                "These tasks wait for each other: C -> D -> C.",
                "These tasks wait for each other: A -> B -> A.",
                "These tasks wait for each other: S -> S.",
            ]
        );
    }

    #[test]
    fn a_very_long_chain_does_not_overflow() {
        let mut tasks = vec![task("T0", &["T50000"])];
        for n in 1..=50_000 {
            tasks.push(task(&format!("T{n}"), &[&format!("T{}", n - 1)]));
        }
        let found = check_roadmap(&plan(tasks), JobSize::Large);
        assert!(matches!(&found[..], [PlanProblem::Cycle { path }] if path.len() == 50_002));
    }

    #[test]
    fn a_dependency_must_exist() {
        assert_eq!(
            after(|t| t.depends_on = vec!["T9".into()]),
            ["Task T1 depends on T9, which is not in the plan."]
        );
    }

    #[test]
    fn a_dependency_may_be_in_another_milestone() {
        let mut p = plan(vec![task("T1", &[])]);
        p.milestones
            .extend(plan(vec![task("T2", &["T1"])]).milestones);
        p.token_estimate = 200;
        assert_eq!(problems(&p), [""; 0]);
    }

    #[test]
    fn an_id_is_used_once() {
        let p = plan(vec![task("T1", &[]), task("T1", &[]), task("T1", &[])]);
        assert_eq!(problems(&p), ["The id T1 is used by more than one task."]);
    }

    #[test]
    fn a_task_needs_acceptance_criteria() {
        let expected = ["Task T1 has no acceptance criteria."];
        assert_eq!(after(|t| t.acceptance_criteria.clear()), expected);
        assert_eq!(
            after(|t| t.acceptance_criteria = vec![" ".into()]),
            expected
        );
    }

    #[test]
    fn a_task_needs_a_scope() {
        let expected = ["Task T1 has no scope."];
        assert_eq!(after(|t| t.scope_paths.clear()), expected);
        assert_eq!(after(|t| t.scope_paths = vec!["".into()]), expected);
    }

    #[test]
    fn one_empty_entry_in_a_list_is_named() {
        assert_eq!(
            after(|t| t.scope_paths.push(String::new())),
            ["Task T1 has no text in one of its scope paths."]
        );
    }

    #[test]
    fn research_needs_no_scope_but_a_given_one_is_right() {
        let research = |scope: &[&str]| {
            after(|t| {
                t.tags = vec!["Research".into()];
                t.scope_paths = scope.iter().map(|s| (*s).into()).collect();
            })
        };
        assert_eq!(research(&[]), [""; 0]);
        assert_eq!(research(&["docs/**"]), [""; 0]);
        assert_eq!(research(&["**"]).len(), 1);
        assert_eq!(research(&["../x"]).len(), 1);
    }

    #[test]
    fn a_scope_is_not_the_whole_project() {
        for wide in ["**", "**/*", "./**", ".", "./", "*/**", "**/**"] {
            assert_eq!(
                after(|t| t.scope_paths = vec![wide.into()]),
                [format!(
                    "Task T1 may edit the whole project (\"{wide}\"); name the folders or files it needs."
                )]
            );
        }
        for fine in ["Cargo.toml", "src/**", "**/*.md", "./docs/**", "a..b/c"] {
            assert_eq!(
                after(|t| t.scope_paths = vec![fine.into()]),
                [""; 0],
                "{fine}"
            );
        }
    }

    #[test]
    fn paths_stay_inside_the_project() {
        for outside in [
            "/etc/**",
            "../web-app/**",
            "src/../../x",
            "~/x",
            "C:/x",
            "src\\x",
        ] {
            let expected = [format!(
                "Task T1 has the path \"{outside}\"; paths are relative to the project, with \"/\" and without \"..\"."
            )];
            assert_eq!(after(|t| t.scope_paths = vec![outside.into()]), expected);
            assert_eq!(after(|t| t.context_files = vec![outside.into()]), expected);
        }
    }

    #[test]
    fn a_scope_can_be_read() {
        let found = after(|t| t.scope_paths = vec!["src/{a,b".into(), "app/[id]/**".into()]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("src/{a,b") && found[0].contains("not a valid glob"));
        // The files to read are names, not globs.
        assert_eq!(after(|t| t.context_files = vec!["src/{a".into()]), [""; 0]);
    }

    #[test]
    fn texts_are_filled_in() {
        assert_eq!(after(|t| t.title = " ".into()), ["Task T1 has no title."]);
        assert_eq!(
            after(|t| t.description.clear()),
            ["Task T1 has no description."]
        );
        assert_eq!(
            after(|t| t.id.clear()),
            ["The task \"Build T1\" has no id."]
        );
        let mut p = plan(vec![task("T1", &[])]);
        p.milestones[0].title.clear();
        p.milestones[0].goal.clear();
        assert_eq!(
            problems(&p),
            ["Milestone 1 has no title.", "Milestone 1 has no goal."]
        );
    }

    #[test]
    fn a_milestone_needs_tasks_and_a_plan_needs_milestones() {
        let mut p = plan(vec![task("T1", &[])]);
        p.milestones.extend(plan(vec![]).milestones);
        assert_eq!(problems(&p), ["Milestone 2 has no tasks."]);
        p.milestones.clear();
        assert_eq!(problems(&p), ["The plan has no tasks."]);
    }

    #[test]
    fn estimates_add_up() {
        let mut p = plan(vec![task("T1", &[]), task("T2", &[])]);
        p.milestones[0].token_estimate = 250;
        assert_eq!(
            problems(&p),
            [
                "Milestone 1 says 250 tokens, but its tasks add up to 200.",
                "The plan says 200 tokens, but its milestones add up to 250.",
            ]
        );
    }

    #[test]
    fn an_estimate_is_more_than_zero() {
        let mut p = plan(vec![task("T1", &[]), task("T2", &[])]);
        p.milestones[0].tasks[0].token_estimate = 0;
        p.milestones[0].tasks[1].token_estimate = 200;
        assert_eq!(
            problems(&p),
            ["Task T1 has an estimate of 0 tokens; it must be more than 0."]
        );
    }

    #[test]
    fn a_huge_estimate_does_not_overflow() {
        let mut p = plan(vec![task("T1", &[]), task("T2", &[])]);
        for t in &mut p.milestones[0].tasks {
            t.token_estimate = i64::MAX;
        }
        assert_eq!(problems(&p).len(), 1);
    }

    #[test]
    fn the_number_of_tasks_fits_the_size() {
        let tasks = |n: usize| plan((0..n).map(|i| task(&format!("T{i}"), &[])).collect());
        let ok = |n, size| check_roadmap(&tasks(n), size).is_empty();
        assert!(ok(1, JobSize::Small) && !ok(2, JobSize::Small));
        assert!(!ok(2, JobSize::Medium) && ok(3, JobSize::Medium));
        assert!(ok(8, JobSize::Medium) && !ok(9, JobSize::Medium));
        assert!(ok(1, JobSize::Large) && ok(40, JobSize::Large));
        assert_eq!(
            texts(check_roadmap(&tasks(9), JobSize::Medium)),
            ["The plan has 9 tasks; it needs 3 to 8."]
        );
    }

    fn size_answer() -> SizeAnswer {
        SizeAnswer {
            size: JobSize::Large,
            reasons: vec!["Needs a schema change.".into()],
            tags: vec!["db".into()],
            token_estimates: SizeEstimates {
                small: 100,
                medium: 200,
                large: 200,
            },
        }
    }

    #[test]
    fn a_size_has_reasons_and_growing_estimates() {
        assert_eq!(check_size(&size_answer()), []);

        let mut a = size_answer();
        a.reasons = vec![" ".into()];
        a.token_estimates.large = 150;
        assert_eq!(
            texts(check_size(&a)),
            [
                "The size has no reasons.",
                "The estimate for large is lower than the one for medium.",
            ]
        );

        let mut a = size_answer();
        a.reasons = vec!["Because.".into(); 6];
        a.token_estimates.small = -1;
        assert_eq!(
            texts(check_size(&a)),
            [
                "The size has 6 reasons; it needs 1 to 5.",
                "The size small has an estimate of -1 tokens; it must be more than 0.",
            ]
        );
    }

    fn question(options: &[&str], default: &str) -> Question {
        Question {
            question: "When is the rate fixed?".into(),
            options: options.iter().map(|o| (*o).into()).collect(),
            default_option: default.into(),
        }
    }

    #[test]
    fn documents_have_a_title_and_a_text() {
        let documents = |rules: &str, prd: &str| {
            texts(check_documents(&DocumentsAnswer {
                rules: rules.into(),
                prd: prd.into(),
                architecture: "\n# Architecture\n\nOne service.".into(),
            }))
        };
        assert_eq!(documents("# Rules\n- Cents", "# PDF\n## Goal"), [""; 0]);
        assert_eq!(
            documents("Use cents.", "# PDF\n \n"),
            [
                "RULES.md does not start with a title line, such as \"# Rules\".",
                "PRD.md has no text.",
            ]
        );
        assert_eq!(documents("", "# \nText").len(), 2);
    }

    fn question_problems(questions: Vec<Question>) -> Vec<String> {
        texts(check_questions(&QuestionsAnswer { questions }))
    }

    #[test]
    fn questions_can_be_answered() {
        let good = question(&["On issue", "On payment"], "On issue");
        assert_eq!(question_problems(vec![]), [""; 0]);
        assert_eq!(question_problems(vec![good.clone(); 5]), [""; 0]);
        assert_eq!(
            question_problems(vec![good.clone(); 6]),
            ["The list has 6 questions; it needs at most 5."]
        );

        let mut blank = good.clone();
        blank.question.clear();
        assert_eq!(
            question_problems(vec![
                blank,
                question(&["Yes", "No"], "Maybe"),
                question(&["Yes"], "Yes"),
                question(&["Yes", "Yes", "Yes"], "Yes"),
                question(&["Yes", " "], "Yes"),
            ]),
            [
                "Question 1 has no text.",
                "Question 2 has the default \"Maybe\", which is not one of its options.",
                "Question 3 has 1 options; it needs 2 to 4.",
                "Question 4 offers \"Yes\" more than once.",
                "Question 5 has no text in one of its options.",
            ]
        );
    }
}
