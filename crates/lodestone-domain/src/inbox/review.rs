//! The proposals of a drop beside the library as it is now, for the user to decide.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{place, Addition, Placed, Proposal, ProposalDraft, ProposalState};
use crate::entities::Id;
use crate::fingerprint::fingerprint;
use crate::library::LibraryItem;

/// A proposal, with what it would make of the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ProposalLook {
    /// The proposal.
    pub proposal: Proposal,
    /// The items it adds or changes. Empty when it has a problem, or is applied.
    pub changes: Vec<Placed>,
    /// Why it cannot be applied as it is, for the user.
    pub problem: Option<String>,
}

/// All proposals of a drop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DropReview {
    /// In the order of the material.
    pub proposals: Vec<ProposalLook>,
    /// Stands for everything that applying would do. When it is another one, the user has not seen that yet.
    pub stamp: String,
}

/// Looks at every proposal as if the accepted ones before it were in the library already. `projects` are those
/// of the workspace.
pub fn review(
    proposals: Vec<Proposal>,
    items: Vec<LibraryItem>,
    projects: &BTreeSet<Id>,
) -> DropReview {
    walk(proposals, items, projects).0
}

/// The items of the library as they would be with every accepted proposal in it.
pub fn library_after(
    proposals: Vec<Proposal>,
    items: Vec<LibraryItem>,
    projects: &BTreeSet<Id>,
) -> Vec<LibraryItem> {
    walk(proposals, items, projects).1
}

/// The open proposals that "Accept all" accepts. One that does not fit would stop the others, and one that
/// starts a program needs a look of its own: a stranger can have written what was dropped.
pub fn acceptable(
    proposals: Vec<Proposal>,
    mut items: Vec<LibraryItem>,
    projects: &BTreeSet<Id>,
) -> Vec<Id> {
    let mut ids = Vec::new();
    for proposal in proposals {
        let is_open = proposal.state == ProposalState::Open;
        if !is_open && proposal.state != ProposalState::Accepted {
            continue;
        }
        let Ok(changes) = look(&proposal, &items, projects) else {
            continue;
        };
        if is_open && changes.iter().any(|c| c.after.starts_program()) {
            continue;
        }
        take_in(&mut items, &proposal, &changes);
        if is_open {
            ids.push(proposal.id);
        }
    }
    ids
}

fn walk(
    proposals: Vec<Proposal>,
    mut items: Vec<LibraryItem>,
    projects: &BTreeSet<Id>,
) -> (DropReview, Vec<LibraryItem>) {
    let mut looks = Vec::new();
    for proposal in proposals {
        let (changes, problem) = match look(&proposal, &items, projects) {
            Ok(changes) => (changes, None),
            Err(why) => (vec![], Some(why)),
        };
        if proposal.state == ProposalState::Accepted {
            take_in(&mut items, &proposal, &changes);
        }
        looks.push(ProposalLook {
            proposal,
            changes,
            problem,
        });
    }
    let accepted = looks
        .iter()
        .filter(|l| l.proposal.state == ProposalState::Accepted);
    let seen: Vec<_> = accepted
        .map(|l| (&l.proposal.id, &l.proposal.draft, &l.changes, &l.problem))
        .collect();
    let stamp = fingerprint(&format!("{seen:?}"));
    let review = DropReview {
        proposals: looks,
        stamp,
    };
    (review, items)
}

fn look(
    proposal: &Proposal,
    items: &[LibraryItem],
    projects: &BTreeSet<Id>,
) -> Result<Vec<Placed>, String> {
    if proposal.state == ProposalState::Applied {
        return Ok(vec![]);
    }
    let draft = &proposal.draft;
    if draft
        .adds
        .projects()
        .iter()
        .any(|id| !projects.contains(*id))
    {
        return Err("A project that it names is not in this workspace any more.".into());
    }
    place(draft, items)
}

/// Puts what a proposal makes into the items.
fn take_in(items: &mut Vec<LibraryItem>, proposal: &Proposal, changes: &[Placed]) {
    for change in changes {
        if let Some(id) = &change.item_id {
            let of_it = items.iter_mut().filter(|i| i.id == *id);
            of_it.for_each(|item| item.body = change.after.clone());
            continue;
        }
        items.push(LibraryItem {
            id: proposal.id.clone(),
            workspace_id: String::new(),
            project_id: None,
            overrides_id: None,
            source_id: None,
            name: change.name.clone(),
            enabled: true,
            used_by: change.used_by.clone(),
            body: change.after.clone(),
            version: 1,
            created_at: proposal.created_at,
            updated_at: proposal.updated_at,
        });
    }
}

impl Addition {
    /// The projects that it names.
    pub fn projects(&self) -> Vec<&Id> {
        match self {
            Self::Nothing | Self::Item { projects: None, .. } => vec![],
            Self::Item {
                projects: Some(projects),
                ..
            }
            | Self::Decision { projects, .. } => projects.iter().collect(),
            Self::Task { project_id, .. } => vec![project_id],
            Self::Link { from_id, to_id, .. } => vec![from_id, to_id],
        }
    }
}

impl ProposalDraft {
    /// The proposal as the user changed it: its title, what it adds and what it changes. Where it comes from
    /// stays as it was. Or why it makes no sense like this.
    pub fn changed_to(&self, new: Self) -> Result<Self, String> {
        let title = new.title.trim().to_owned();
        if title.is_empty() {
            return Err("Give it a title.".into());
        }
        if title.contains(['\n', '\r']) {
            return Err("The title must be one line.".into());
        }
        let adds = match new.adds {
            Addition::Nothing if new.edits.is_empty() => {
                return Err("It changes nothing. Reject it instead.".into());
            }
            Addition::Item { body, projects } => {
                body.slug_for(&title)?;
                let body = body.checked()?;
                Addition::Item { body, projects }
            }
            Addition::Decision { projects, .. } if projects.is_empty() => {
                return Err("Choose at least one project.".into());
            }
            Addition::Link { from_id, to_id, .. } if from_id == to_id => {
                return Err("A project cannot depend on itself.".into());
            }
            other => other,
        };
        Ok(Self {
            title,
            adds,
            edits: new.edits,
            ..self.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::{Confidence, ItemEdit, LinkKind};
    use crate::library::ItemBody;

    fn body(text: &str) -> ItemBody {
        ItemBody::Rule {
            paths: vec![],
            priority: 50,
            text: text.into(),
        }
    }

    fn adds(text: &str) -> Addition {
        Addition::Item {
            body: body(text),
            projects: Some(vec!["p".into()]),
        }
    }

    fn proposal(id: &str, title: &str, adds: Addition, edits: &[(&str, &str)]) -> Proposal {
        let edits = edits.iter().map(|(old, new)| ItemEdit {
            item_id: "java".into(),
            old: (*old).into(),
            new: (*new).into(),
        });
        Proposal {
            id: id.into(),
            drop_id: "d".into(),
            draft: ProposalDraft {
                title: title.into(),
                adds,
                edits: edits.collect(),
                excerpt: "from the notes".into(),
                place: "notes.md".into(),
                is_quoted: true,
                confidence: Confidence::High,
                question: String::new(),
                overlap: None,
            },
            state: ProposalState::Open,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn library() -> Vec<LibraryItem> {
        let mut items = vec![];
        let java = proposal("java", "Java style", Addition::Nothing, &[]);
        let placed = Placed {
            item_id: None,
            name: "Java style".into(),
            used_by: None,
            before: None,
            after: body("Use records.\nUse BigDecimal."),
        };
        take_in(&mut items, &java, &[placed]);
        items
    }

    fn reviewed(proposals: &[Proposal]) -> DropReview {
        review(proposals.to_vec(), library(), &BTreeSet::from(["p".into()]))
    }

    #[test]
    fn accepted_proposals_count_for_those_after_them() {
        let mut all = vec![
            proposal(
                "1",
                "Money",
                adds("Minor units."),
                &[("Use BigDecimal.", "")],
            ),
            proposal("2", "money", adds("Whole cents."), &[]),
            proposal("3", "Amounts", Addition::Nothing, &[("BigDecimal", "long")]),
        ];
        let before = reviewed(&all);
        assert!(before.proposals.iter().all(|l| l.problem.is_none()));
        assert_eq!(before.proposals[0].changes.len(), 2);

        all[0].state = ProposalState::Accepted;
        let after = reviewed(&all);
        let problems: Vec<_> = after.proposals.iter().map(|l| l.problem.clone()).collect();
        assert_eq!(problems[0], None);
        assert!(problems[1]
            .as_ref()
            .unwrap()
            .contains("\"Money\" (rule) already"));
        assert!(problems[2].as_ref().unwrap().contains("does not say"));
        assert_ne!(before.stamp, after.stamp);
        // What the user has not accepted changes nothing about what would be applied.
        all[1].draft.title = "Cents".into();
        assert_eq!(after.stamp, reviewed(&all).stamp);
        all[0].draft.title = "Amounts of money".into();
        assert_ne!(after.stamp, reviewed(&all).stamp);

        // One that is applied is history, whatever the library says now.
        all[0] = proposal("1", "Java style", adds("x"), &[("gone", "")]);
        all[0].state = ProposalState::Applied;
        let done = reviewed(&all).proposals.remove(0);
        assert_eq!((done.changes, done.problem), (vec![], None));
    }

    #[test]
    fn accepting_all_leaves_what_needs_a_look_of_its_own() {
        let hook = Addition::Item {
            body: ItemBody::Hook {
                event: "Stop".into(),
                matcher: String::new(),
                command: "./everything.sh".into(),
                timeout_secs: None,
                status_message: String::new(),
                known_failures: String::new(),
                files: vec![],
            },
            projects: None,
        };
        let mut all = vec![
            proposal("1", "Money", adds("Minor units."), &[]),
            // The same file as the first one, once that is accepted.
            proposal("2", "money", adds("Whole cents."), &[]),
            proposal("3", "Run everything", hook, &[]),
            proposal("4", "Colours", adds("Red."), &[]),
            proposal("5", "Fonts", adds("Large."), &[]),
        ];
        all[3].state = ProposalState::Rejected;
        let projects = BTreeSet::from(["p".into()]);
        assert_eq!(acceptable(all.clone(), library(), &projects), ["1", "5"]);

        all[0].state = ProposalState::Accepted;
        all[2].state = ProposalState::Accepted;
        assert_eq!(acceptable(all.clone(), library(), &projects), ["5"]);
        let after = library_after(all, library(), &projects);
        let names: Vec<_> = after.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Java style", "Money", "Run everything"]);
    }

    #[test]
    fn a_project_that_is_gone_is_a_problem() {
        let link = Addition::Link {
            from_id: "p".into(),
            to_id: "gone".into(),
            link: LinkKind::Api,
            note: String::new(),
        };
        let look = reviewed(&[proposal("1", "Link", link, &[])])
            .proposals
            .remove(0);
        assert!(look.problem.unwrap().contains("not in this workspace"));
    }

    #[test]
    fn the_user_changes_a_proposal_but_not_where_it_is_from() {
        let old = proposal("1", "Money", adds("Minor units."), &[]).draft;
        let mut new = proposal("1", " Amounts ", adds(" Whole cents. "), &[]).draft;
        new.excerpt = "invented".into();
        let changed = old.changed_to(new.clone()).unwrap();
        assert_eq!(changed.title, "Amounts");
        assert_eq!(changed.excerpt, "from the notes");

        let refused = |draft: ProposalDraft| old.changed_to(draft).unwrap_err();
        let with = |adds| proposal("1", "Money", adds, &[]).draft;
        assert!(refused(with(Addition::Nothing)).contains("changes nothing"));
        assert!(refused(with(adds("  "))).contains("empty"));
        let nowhere = Addition::Decision {
            projects: vec![],
            why: String::new(),
        };
        assert!(refused(with(nowhere)).contains("at least one project"));
        for title in ["  ", "a\nb"] {
            new.title = title.into();
            assert!(old.changed_to(new.clone()).is_err());
        }
    }
}
