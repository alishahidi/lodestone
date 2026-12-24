//! What Claude Code answers when it plans a change set, and what can be used of it.
//!
//! As in [`crate::plan`], the doc comments of the answer become the descriptions that the model reads.

use serde::{Deserialize, Serialize};

use super::{ChangePlan, ChangeSet, PartPlan, PlannedChange};
use crate::entities::Id;
use crate::links::MAX_NOTE;
use crate::plan::check::{check_task, check_title, PlanProblem};
use crate::research::{has_tag, RESEARCH_TAG};
use crate::text::{one_line, visible};

/// Longest reason why a project changes or not, in characters.
const MAX_WHY: usize = 300;

/// One change in several projects: what each project does, and what they agree on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ChangeSetAnswer {
    /// Short name of the whole change on one line, such as `Rename amount to amountMinor`.
    pub title: String,
    /// What the projects agree on, so that their parts fit together: exact names, types, addresses and formats, and what
    /// must go on working. Markdown, at most 4,000 characters. Every task is told it, word for word.
    pub contract: String,
    /// The projects that change, each once, in the order in which it is best to change them.
    pub changes: Vec<ProjectChange>,
    /// The projects of the list that stay as they are, each once.
    pub unchanged: Vec<UnchangedProject>,
    /// What to say to the user when they asked for another plan. Leave it out when they did not.
    #[serde(default)]
    pub reply: String,
}

/// The part of one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ProjectChange {
    /// The name of the project, as it stands in the list.
    pub project: String,
    /// Why it must change, in one short sentence.
    pub why: String,
    /// Its one task.
    pub task: PartPlan,
}

/// A project that needs no change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct UnchangedProject {
    /// The name of the project, as it stands in the list.
    pub project: String,
    /// Why it can stay as it is, in one short sentence.
    pub why: String,
}

impl ChangeSetAnswer {
    /// A plan as it would be answered, to show it to the model again.
    pub fn of(change: &ChangeSet, names: &[(Id, String)]) -> Self {
        let name = |id: &Id| {
            let known = names.iter().find(|(own, _)| own == id);
            known.map(|(_, name)| name.clone()).unwrap_or_default()
        };
        let mut answer = Self {
            title: change.title.clone(),
            contract: change.contract.clone(),
            changes: vec![],
            unchanged: vec![],
            reply: String::new(),
        };
        for part in &change.parts {
            let (project, why) = (name(&part.project_id), part.why.clone());
            match part.plan.clone() {
                Some(task) => answer.changes.push(ProjectChange { project, why, task }),
                None => answer.unchanged.push(UnchangedProject { project, why }),
            }
        }
        answer
    }
}

/// Everything that is wrong with the part of a project, after the user changed it by hand.
pub fn check_part(plan: &PartPlan, project: &str) -> Vec<ChangeProblem> {
    let mut of_plan = Vec::new();
    check_task(&mut of_plan, &plan.as_planned(project));
    let mut problems: Vec<_> = of_plan.into_iter().map(ChangeProblem::from).collect();
    if has_tag(&plan.tags, RESEARCH_TAG) {
        problems.push(ChangeProblem::Research(project.to_owned()));
    }
    problems
}

/// Something wrong with a planned change set. The text is for the user and for the model that corrects it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChangeProblem {
    /// Something that any plan can have.
    #[error(transparent)]
    Plan(#[from] PlanProblem),
    /// Research changes nothing, so there would be nothing to check together, to approve or to roll back.
    #[error("The task for {0} is tagged `research`. Such a task changes no files; here every task changes its project. Leave the tag out.")]
    Research(String),
    /// A name that no project of the list has.
    #[error("There is no project \"{name}\" in the list. These are: {}.", .known.join(", "))]
    UnknownProject {
        /// The name.
        name: String,
        /// The projects there are.
        known: Vec<String>,
    },
    /// A project with two parts, or with a part although it stays as it is.
    #[error("The project {0} is there more than once. Each project has one task, or stands in `unchanged`.")]
    ProjectTwice(String),
    /// A project that nothing is said about.
    #[error("Nothing is said about the project {0}. Give it a task, or name it in `unchanged` with the reason.")]
    ProjectMissing(String),
    /// Nothing says how the parts fit together.
    #[error("The contract is empty, but {0} projects change. Say what they agree on.")]
    NoContract(usize),
    /// More than every task can be told.
    #[error("The contract has {0} characters; it can have at most {MAX_NOTE}.")]
    LongContract(usize),
}

/// Turns the answer into a plan, or says everything that is wrong with it. `names` are the projects that the user chose,
/// each with the name that stood in the list.
pub fn check_change_set(
    answer: &ChangeSetAnswer,
    names: &[(Id, String)],
) -> Result<ChangePlan, Vec<ChangeProblem>> {
    let mut problems: Vec<ChangeProblem> = Vec::new();
    let mut of_plan = Vec::new();
    check_title(&mut of_plan, "The change", &answer.title);
    problems.extend(of_plan.into_iter().map(ChangeProblem::from));
    for change in &answer.changes {
        problems.extend(check_part(&change.task, change.project.trim()));
    }

    let contract = visible(answer.contract.trim());
    match contract.chars().count() {
        0 if answer.changes.len() > 1 => {
            problems.push(ChangeProblem::NoContract(answer.changes.len()));
        }
        length if length > MAX_NOTE => problems.push(ChangeProblem::LongContract(length)),
        _ => {}
    }

    let changes = answer.changes.iter();
    let changes = changes.map(|c| (&c.project, &c.why, Some(c.task.clone())));
    let same = answer.unchanged.iter().map(|u| (&u.project, &u.why, None));
    let mut parts: Vec<PlannedChange> = Vec::new();
    for (name, why, plan) in changes.chain(same) {
        let known = |(_, own): &&(Id, String)| own.eq_ignore_ascii_case(name.trim());
        let Some((project_id, own)) = names.iter().find(known) else {
            problems.push(ChangeProblem::UnknownProject {
                name: name.clone(),
                known: names.iter().map(|(_, name)| name.clone()).collect(),
            });
            continue;
        };
        if parts.iter().any(|p| p.project_id == *project_id) {
            problems.push(ChangeProblem::ProjectTwice(own.clone()));
            continue;
        }
        parts.push(PlannedChange {
            project_id: project_id.clone(),
            why: one_line(why, MAX_WHY),
            plan,
        });
    }
    let is_missing = |(id, _): &&(Id, String)| !parts.iter().any(|p| p.project_id == *id);
    let missing = names.iter().filter(is_missing);
    problems.extend(missing.map(|(_, name)| ChangeProblem::ProjectMissing(name.clone())));
    if problems.is_empty() {
        let title = one_line(&answer.title, usize::MAX);
        return Ok(ChangePlan {
            title,
            contract,
            parts,
        });
    }
    Err(problems)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::TaskSize;

    fn names() -> Vec<(Id, String)> {
        [("1", "billing-api"), ("2", "web-app"), ("3", "docs")]
            .map(|(id, name)| (id.into(), name.into()))
            .into()
    }

    fn change(project: &str) -> ProjectChange {
        ProjectChange {
            project: project.into(),
            why: " It has\nthe field. ".into(),
            task: PartPlan {
                title: "Rename the field".into(),
                description: "Rename it.".into(),
                tags: vec![],
                size: TaskSize::S,
                scope_paths: vec!["src/**".into()],
                context_files: vec![],
                acceptance_criteria: vec!["It is renamed.".into()],
                token_estimate: 40_000,
            },
        }
    }

    fn answer() -> ChangeSetAnswer {
        ChangeSetAnswer {
            title: "Rename amount".into(),
            contract: "\nThe field is `amount\u{200b}Minor`.\n".into(),
            changes: vec![change("Web-App "), change("billing-api")],
            unchanged: vec![UnchangedProject {
                project: "docs".into(),
                why: "It names no field.".into(),
            }],
            reply: String::new(),
        }
    }

    fn problems(edit: impl Fn(&mut ChangeSetAnswer)) -> String {
        let mut answer = answer();
        edit(&mut answer);
        let found = check_change_set(&answer, &names()).unwrap_err();
        found
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_right_answer_becomes_a_plan_with_the_ids_of_the_projects() {
        let plan = check_change_set(&answer(), &names()).unwrap();
        assert_eq!(plan.contract, "The field is `amountMinor`.");
        let parts: Vec<_> = plan
            .parts
            .iter()
            .map(|p| (p.project_id.as_str(), p.why.as_str(), p.plan.is_some()))
            .collect();
        assert_eq!(
            parts,
            [
                ("2", "It has the field.", true),
                ("1", "It has the field.", true),
                ("3", "It names no field.", false)
            ]
        );
    }

    #[test]
    fn every_project_is_named_once() {
        assert!(problems(|a| a.changes[0].project = "mobile".into())
            .contains("no project \"mobile\" in the list. These are: billing-api, web-app, docs."));
        assert!(problems(|a| a.changes[0].project = "docs".into())
            .contains("docs is there more than once"));
        let missing = problems(|a| a.unchanged.clear());
        assert_eq!(missing, "Nothing is said about the project docs. Give it a task, or name it in `unchanged` with the reason.");
    }

    #[test]
    fn several_projects_need_a_contract_that_fits() {
        assert!(problems(|a| a.contract = " ".into()).contains("2 projects change"));
        assert!(problems(|a| a.contract = "é".repeat(MAX_NOTE + 1)).contains("4001 characters"));
        // One project alone agrees with nobody, and nothing has to change at all.
        let mut alone = answer();
        alone.contract = String::new();
        for left in [1, 0] {
            alone.changes.truncate(left);
            let named = |name: &str| UnchangedProject {
                project: name.into(),
                why: "No.".into(),
            };
            alone.unchanged = ["docs", "billing-api", "web-app"][..3 - left]
                .iter()
                .map(|n| named(n))
                .collect();
            assert!(check_change_set(&alone, &names()).is_ok(), "{left}");
        }
    }

    #[test]
    fn a_part_changes_its_project_and_is_no_research() {
        let found = problems(|a| a.changes[0].task.tags = vec!["#Research".into()]);
        assert!(found.contains("is tagged `research`"), "{found}");
    }

    #[test]
    fn a_part_is_checked_like_every_task() {
        let found = problems(|a| {
            a.title = "x".repeat(101);
            a.changes[0].task.scope_paths = vec!["**".into()];
            a.changes[1].task.acceptance_criteria.clear();
            a.changes[1].task.context_files = vec!["../web-app/src/a.ts".into()];
        });
        for part in [
            "The change has a title",
            "Web-App may edit the whole project",
            "billing-api has no acceptance criteria",
            "../web-app/src/a.ts",
        ] {
            assert!(found.contains(part), "{part} not in {found}");
        }
    }
}
