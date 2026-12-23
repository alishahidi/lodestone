//! Which proposals of an answer can be used. The model names items and projects by what it was given,
//! and its words must stand in the material: otherwise the user could not check them.

use super::answer::{AddsAnswer, AlignAnswer, AlignmentAnswer, ProposalAnswer, ProposalsAnswer};
use super::place::covering;
use super::{
    place, Addition, ItemEdit, Material, MaterialContent, Overlap, ProposalDraft, Removal,
    MAX_TITLE,
};
use crate::entities::Id;
use crate::library::{ItemBody, LibraryItem};

/// The priority of a rule that nobody gave one.
const PRIORITY: u8 = 50;

/// Longest title, and longest excerpt, in characters.
const MAX_EXCERPT: usize = 2_000;

/// Why words cannot be shown to the user.
const NOT_THERE: &str = "the words that it quotes are not in what you dropped.";

/// What the model was given.
#[derive(Debug, Clone, Copy)]
pub struct KnownHere<'a> {
    /// The items of the library. The first one is `L1`.
    pub items: &'a [LibraryItem],
    /// The ids of the projects, each with the name that the model was given.
    pub projects: &'a [(Id, String)],
    /// What was dropped.
    pub material: &'a [Material],
}

/// An answer, as far as it can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// What can be shown to the user.
    pub drafts: Vec<ProposalDraft>,
    /// What cannot, and why: one sentence for each.
    pub left_out: Vec<String>,
}

/// Turns an answer into proposals for the user. One that cannot be used costs only itself.
pub fn check_proposals(answer: ProposalsAnswer, known: KnownHere<'_>) -> Checked {
    let all = answer.proposals.into_iter();
    check_each(all.map(|proposal| (proposal, vec![])), known)
}

/// Turns the answer about the library itself into proposals. Its items are the material.
pub fn check_alignment(answer: AlignmentAnswer, known: KnownHere<'_>) -> Checked {
    let all = answer.proposals.into_iter();
    let mut checked = check_each(all.map(|align| known.as_proposal(align)), known);
    for why in &mut checked.left_out {
        *why = why.replace(
            NOT_THERE,
            "the words that it quotes are not in the library.",
        );
    }
    checked
}

/// Each proposal comes with the numbers of the items that it removes.
fn check_each(
    proposals: impl Iterator<Item = (ProposalAnswer, Vec<String>)>,
    known: KnownHere<'_>,
) -> Checked {
    let mut checked = Checked {
        drafts: vec![],
        left_out: vec![],
    };
    for (proposal, removes) in proposals {
        let title = one_line(&proposal.title);
        match known.draft(proposal, &removes) {
            Ok(draft) => checked.drafts.push(draft),
            Err(why) => checked
                .left_out
                .push(format!("\"{title}\" was left out: {why}")),
        }
    }
    checked
}

impl KnownHere<'_> {
    /// A change of the library in the form of every other proposal. It adds nothing.
    fn as_proposal(&self, answer: AlignAnswer) -> (ProposalAnswer, Vec<String>) {
        // The name of the item is the name of its part. One that is not there is found by the words.
        let item = self.item(&answer.item);
        let proposal = ProposalAnswer {
            title: answer.title,
            adds: AddsAnswer::Nothing,
            edits: answer.edits,
            excerpt: answer.excerpt,
            part: item.map(|i| i.name.clone()).unwrap_or_default(),
            confidence: answer.confidence,
            question: answer.question,
            overlap: answer.overlap,
        };
        (proposal, answer.removes)
    }

    fn draft(&self, answer: ProposalAnswer, removes: &[String]) -> Result<ProposalDraft, String> {
        let title = one_line(&answer.title);
        if title.is_empty() {
            return Err("it has no title.".into());
        }
        if title.chars().count() > MAX_TITLE {
            return Err("its title is too long.".into());
        }
        let excerpt = answer.excerpt.trim().trim_matches('"').to_owned();
        if excerpt.is_empty() {
            return Err("it does not say where it comes from.".into());
        }
        if excerpt.chars().count() > MAX_EXCERPT {
            return Err("it quotes too much of the material.".into());
        }
        let (part, is_quoted) = self.part(&answer.part, &excerpt)?;
        let edits = answer.edits.into_iter().map(|e| {
            Ok(ItemEdit {
                item_id: self.item(&e.item)?.id.clone(),
                old: e.old,
                new: e.new,
            })
        });
        let edits: Vec<ItemEdit> = edits.collect::<Result<_, String>>()?;
        let edits: Vec<_> = edits.into_iter().filter(|e| e.old != e.new).collect();
        // Only a remark, so one that names nothing is no reason to lose the proposal.
        let overlap = answer.overlap.and_then(|o| {
            Some(Overlap {
                item_id: self.item(&o.item).ok()?.id.clone(),
                why: one_line(&o.why),
                merge: one_line(&o.merge),
            })
        });
        let all_gone: Vec<&Id> = removes
            .iter()
            .filter_map(|number| Some(&self.item(number).ok()?.id))
            .collect();
        let named = edits.iter().map(|e| &e.item_id);
        let named = named.chain(overlap.iter().map(|o| &o.item_id));
        let named: Vec<&Id> = named.filter(|id| !all_gone.contains(id)).collect();
        let mut gone: Vec<Removal> = Vec::new();
        for number in removes {
            let item = self.item(number)?;
            if gone.iter().any(|g| g.item_id == item.id) {
                continue;
            }
            let stays = covering(item, &named, self.items)?;
            gone.push(Removal {
                item_id: item.id.clone(),
                version: item.version,
                stays_id: stays.id.clone(),
                stays_text: stays.body.text().unwrap_or_default().to_owned(),
            });
        }
        let adds = self.addition(answer.adds)?;
        if adds == Addition::Nothing && edits.is_empty() && gone.is_empty() {
            return Err("it changes nothing.".into());
        }
        let draft = ProposalDraft {
            title,
            adds,
            edits,
            removes: gone,
            excerpt,
            place: part,
            is_quoted,
            confidence: answer.confidence,
            question: one_line(&answer.question),
            overlap,
        };
        place(&draft, self.items)?;
        Ok(draft)
    }

    /// The part of the material that has these words, and whether they were found there. Nobody can look
    /// into a picture.
    fn part(&self, name: &str, excerpt: &str) -> Result<(String, bool), String> {
        let named = self.material.iter().find(|m| m.name == name.trim());
        if let Some(Material {
            content: MaterialContent::File { .. },
            name,
        }) = named
        {
            return Ok((name.clone(), false));
        }
        let wanted = plain(excerpt);
        let says = |m: &&Material| match &m.content {
            MaterialContent::Text(text) => plain(text).contains(&wanted),
            MaterialContent::File { .. } => false,
        };
        let found = named.filter(says).or(self.material.iter().find(says));
        match found {
            Some(part) if !wanted.is_empty() => Ok((part.name.clone(), true)),
            _ => Err(NOT_THERE.into()),
        }
    }

    fn item(&self, number: &str) -> Result<&LibraryItem, String> {
        let at = number
            .trim()
            .trim_start_matches(['L', 'l'])
            .parse::<usize>();
        let item = at.ok().and_then(|n| self.items.get(n.checked_sub(1)?));
        item.ok_or_else(|| format!("there is no item {number} in the library."))
    }

    fn project(&self, name: &str) -> Result<Id, String> {
        let name = name.trim();
        let mut all = self.projects.iter();
        let found = all.find(|(_, known)| known.eq_ignore_ascii_case(name));
        let id = found.map(|(id, _)| id.clone());
        id.ok_or_else(|| format!("there is no project \"{name}\" in this workspace."))
    }

    fn projects(&self, names: &[String]) -> Result<Vec<Id>, String> {
        let mut ids = names
            .iter()
            .map(|name| self.project(name))
            .collect::<Result<Vec<_>, _>>()?;
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    fn addition(&self, adds: AddsAnswer) -> Result<Addition, String> {
        let item = match adds {
            AddsAnswer::Decision { why, projects } => {
                let projects = self.projects(&projects)?;
                if projects.is_empty() {
                    return Err("it does not say which project it is about.".into());
                }
                let why = why.trim().to_owned();
                return Ok(Addition::Decision { projects, why });
            }
            AddsAnswer::Task {
                project,
                description,
                done_when,
            } => {
                let lines = done_when.iter().map(|line| one_line(line));
                return Ok(Addition::Task {
                    project_id: self.project(&project)?,
                    description: description.trim().to_owned(),
                    done_when: lines.filter(|line| !line.is_empty()).collect(),
                });
            }
            AddsAnswer::Link {
                from,
                to,
                link,
                note,
            } => {
                let (from_id, to_id) = (self.project(&from)?, self.project(&to)?);
                if from_id == to_id {
                    return Err("a project cannot depend on itself.".into());
                }
                let note = note.trim().to_owned();
                return Ok(Addition::Link {
                    from_id,
                    to_id,
                    link,
                    note,
                });
            }
            item => item_of(item),
        };
        let Some((body, projects)) = item else {
            return Ok(Addition::Nothing);
        };
        let projects = Some(self.projects(&projects)?).filter(|ids| !ids.is_empty());
        Ok(Addition::Item {
            body: body.checked()?,
            projects,
        })
    }
}

/// The item that an answer adds, and the names of the projects that use it. Only for what adds an item.
fn item_of(adds: AddsAnswer) -> Option<(ItemBody, Vec<String>)> {
    Some(match adds {
        AddsAnswer::Nothing
        | AddsAnswer::Decision { .. }
        | AddsAnswer::Task { .. }
        | AddsAnswer::Link { .. } => return None,
        AddsAnswer::Rule {
            paths,
            text,
            projects,
        } => {
            let priority = PRIORITY;
            let body = ItemBody::Rule {
                paths,
                priority,
                text,
            };
            (body, projects)
        }
        AddsAnswer::Agent {
            description,
            text,
            projects,
        } => {
            let body = ItemBody::Agent {
                description,
                model: None,
                tools: vec![],
                text,
            };
            (body, projects)
        }
        AddsAnswer::Skill {
            description,
            text,
            projects,
        } => {
            let body = ItemBody::Skill {
                description,
                tags: vec![],
                text,
                files: vec![],
            };
            (body, projects)
        }
        AddsAnswer::Hook {
            event,
            matcher,
            command,
            projects,
        } => {
            let body = ItemBody::Hook {
                event,
                matcher,
                command,
                timeout_secs: None,
                status_message: String::new(),
                known_failures: String::new(),
                files: vec![],
            };
            (body, projects)
        }
        AddsAnswer::Command {
            description,
            text,
            projects,
        } => {
            let body = ItemBody::Command {
                description,
                argument_hint: String::new(),
                text,
            };
            (body, projects)
        }
        AddsAnswer::Document {
            path,
            text,
            projects,
        } => (ItemBody::Context { path, text }, projects),
    })
}

fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ")
}

/// A text as it is compared: a model that copies words changes spaces, quotes and the signs of a list.
fn plain(text: &str) -> String {
    let same = |c: char| match c {
        '\u{2018}' | '\u{2019}' | '`' => '\'',
        '\u{201c}' | '\u{201d}' => '"',
        '\u{2010}'..='\u{2015}' => '-',
        '\u{a0}' => ' ',
        c => c,
    };
    let text: String = text
        .chars()
        .map(same)
        .flat_map(char::to_lowercase)
        .collect();
    let lines = text
        .lines()
        .map(|line| line.trim_start_matches([' ', '\t', '-', '*', '>', '#', '\u{2022}']));
    let words: Vec<&str> = lines.flat_map(str::split_whitespace).collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::answer::{EditAnswer, OverlapAnswer};
    use crate::inbox::{Confidence, LinkKind};

    const NOTES: &str =
        "# Friday\n- Prices are always in \u{201c}minor units\u{201d},\n  never doubles.\n";

    fn library() -> Vec<LibraryItem> {
        let item = |id: &str, name: &str, text: &str| LibraryItem {
            id: id.into(),
            workspace_id: "w".into(),
            project_id: None,
            overrides_id: None,
            source_id: None,
            name: name.into(),
            enabled: true,
            used_by: None,
            body: ItemBody::Rule {
                paths: vec![],
                priority: 50,
                text: text.into(),
            },
            version: 1,
            created_at: 0,
            updated_at: 0,
        };
        vec![item("i1", "Java style", "Use BigDecimal for money.")]
    }

    fn material() -> Vec<Material> {
        let picture = MaterialContent::File {
            media_type: "image/png".into(),
            bytes: vec![1],
        };
        let part = |name: &str, content| Material {
            name: name.into(),
            content,
        };
        vec![
            part("Pasted text", MaterialContent::Text("Hello.".into())),
            part("notes.md", MaterialContent::Text(NOTES.into())),
            part("chat.png", picture),
        ]
    }

    fn rule(projects: &[&str]) -> AddsAnswer {
        AddsAnswer::Rule {
            paths: vec![],
            text: "Prices are whole numbers of minor units.".into(),
            projects: projects.iter().map(|&p| p.into()).collect(),
        }
    }

    fn answer(adds: AddsAnswer) -> ProposalAnswer {
        ProposalAnswer {
            title: " Money\nand rounding ".into(),
            adds,
            edits: vec![],
            excerpt: "prices are always in \"minor units\", never doubles".into(),
            part: "notes.md".into(),
            confidence: Confidence::High,
            question: String::new(),
            overlap: None,
        }
    }

    fn check(answer: ProposalAnswer) -> Result<ProposalDraft, String> {
        let (items, material) = (library(), material());
        let projects = [
            ("p1".into(), "shop".into()),
            ("p2".into(), "billing".into()),
        ];
        let known = KnownHere {
            items: &items,
            projects: &projects,
            material: &material,
        };
        let proposals = vec![answer];
        let mut checked = check_proposals(ProposalsAnswer { proposals }, known);
        match checked.drafts.pop() {
            Some(draft) => Ok(draft),
            None => Err(checked.left_out.remove(0)),
        }
    }

    #[test]
    fn a_rule_of_the_notes_becomes_a_proposal() {
        let mut full = answer(rule(&["Shop", "shop", "billing"]));
        full.edits = vec![EditAnswer {
            item: "L1".into(),
            old: "BigDecimal".into(),
            new: "minor units".into(),
        }];
        full.overlap = Some(OverlapAnswer {
            item: "l1".into(),
            why: "Both are about money.".into(),
            merge: "The old one is changed.".into(),
        });
        let draft = check(full).unwrap();
        assert_eq!(draft.title, "Money and rounding");
        assert!(draft.is_quoted);
        assert_eq!(draft.edits[0].item_id, "i1");
        assert_eq!(draft.overlap.unwrap().item_id, "i1");
        let Addition::Item { projects, .. } = draft.adds else {
            panic!("a rule is an item");
        };
        assert_eq!(projects, Some(vec!["p1".into(), "p2".into()]));
        let Addition::Item { projects, .. } = check(answer(rule(&[]))).unwrap().adds else {
            panic!("a rule is an item");
        };
        assert_eq!(projects, None);
    }

    #[test]
    fn the_words_must_stand_in_the_material() {
        let mut invented = answer(rule(&[]));
        invented.excerpt = "Prices are doubles".into();
        assert!(check(invented)
            .unwrap_err()
            .contains("not in what you dropped"));
        let mut only_signs = answer(rule(&[]));
        only_signs.excerpt = "- *".into();
        assert!(check(only_signs).is_err());

        // They stand in another part than the one that is named.
        for named in ["Pasted text", "gone.md"] {
            let mut elsewhere = answer(rule(&[]));
            elsewhere.part = named.into();
            assert_eq!(check(elsewhere).unwrap().place, "notes.md");
        }
        // Nobody can look into a picture, so the user is told that it was not compared.
        let mut picture = answer(rule(&[]));
        picture.part = "chat.png".into();
        let picture = check(picture).unwrap();
        assert_eq!(
            (picture.place.as_str(), picture.is_quoted),
            ("chat.png", false)
        );
    }

    fn align(removes: &[&str], excerpt: &str, stays: &str) -> Result<ProposalDraft, String> {
        let mut items = library();
        items.push(LibraryItem {
            id: "i2".into(),
            name: "Money".into(),
            version: 4,
            ..items[0].clone()
        });
        let part = |i: &LibraryItem| Material {
            name: i.name.clone(),
            content: MaterialContent::Text(i.body.text().unwrap().into()),
        };
        let material: Vec<_> = items.iter().map(part).collect();
        let known = KnownHere {
            items: &items,
            projects: &[],
            material: &material,
        };
        let answer = AlignAnswer {
            title: "Money once".into(),
            edits: vec![],
            removes: removes.iter().map(|&r| r.into()).collect(),
            excerpt: excerpt.into(),
            item: "L2".into(),
            confidence: Confidence::High,
            question: String::new(),
            overlap: Some(OverlapAnswer {
                item: stays.into(),
                why: "Both say it.".into(),
                merge: "One stays.".into(),
            }),
        };
        let proposals = vec![answer];
        let mut checked = check_alignment(AlignmentAnswer { proposals }, known);
        match checked.drafts.pop() {
            Some(draft) => Ok(draft),
            None => Err(checked.left_out.remove(0)),
        }
    }

    #[test]
    fn the_library_itself_is_read_like_a_drop() {
        let words = "Use BigDecimal";
        let draft = align(&["L2", "l2"], words, "L1").unwrap();
        let gone = Removal {
            item_id: "i2".into(),
            version: 4,
            stays_id: "i1".into(),
            stays_text: "Use BigDecimal for money.".into(),
        };
        assert_eq!(draft.removes, [gone]);
        // The words are said by both, and the item that is named counts.
        assert_eq!((draft.place.as_str(), draft.is_quoted), ("Money", true));

        let why = |removes: &[&str], words, stays| align(removes, words, stays).unwrap_err();
        assert!(why(&["L2"], "Use doubles", "L1").contains("not in the library."));
        assert!(why(&["L3"], words, "L1").contains("no item"));
        assert!(why(&[], words, "L1").contains("changes nothing"));
        // Nothing would say it any more.
        assert!(why(&["L2"], words, "L2").contains("something would be lost"));
        assert!(why(&["L1", "L2"], words, "L1").contains("something would be lost"));
    }

    #[test]
    fn what_does_not_exist_is_no_target() {
        assert!(check(answer(rule(&["shop2"])))
            .unwrap_err()
            .contains("no project \"shop2\""));
        for number in ["L0", "L2", "Java style"] {
            let mut change = answer(AddsAnswer::Nothing);
            change.edits = vec![EditAnswer {
                item: number.into(),
                old: "a".into(),
                new: "b".into(),
            }];
            assert!(check(change).unwrap_err().contains("no item"), "{number}");
        }
        // A remark about one that does not exist is only dropped.
        let mut remark = answer(rule(&[]));
        remark.overlap = Some(OverlapAnswer {
            item: "L9".into(),
            why: "x".into(),
            merge: "y".into(),
        });
        assert_eq!(check(remark).unwrap().overlap, None);
    }

    #[test]
    fn what_makes_no_sense_is_left_out_with_a_reason() {
        let link = |from: &str, to: &str| AddsAnswer::Link {
            from: from.into(),
            to: to.into(),
            link: LinkKind::Api,
            note: String::new(),
        };
        let decision = |projects: Vec<String>| AddsAnswer::Decision {
            why: String::new(),
            projects,
        };
        let why = |adds| check(answer(adds)).unwrap_err();
        assert!(why(AddsAnswer::Nothing).contains("changes nothing"));
        assert!(why(link("shop", "shop")).contains("itself"));
        assert!(why(decision(vec![])).contains("which project"));
        assert!(check(answer(link("shop", "billing"))).is_ok());
        assert!(check(answer(decision(vec!["shop".into()]))).is_ok());
        let outside = AddsAnswer::Document {
            path: "../outside.md".into(),
            text: "x".into(),
            projects: vec![],
        };
        assert!(why(outside).starts_with("\"Money and rounding\" was left out: "));
        let mut twin = answer(rule(&[]));
        twin.title = "java style".into();
        assert!(check(twin).unwrap_err().contains("already"));
        let mut long = answer(rule(&[]));
        long.title = "x".repeat(MAX_TITLE + 1);
        assert!(check(long).unwrap_err().contains("too long"));
    }
}
