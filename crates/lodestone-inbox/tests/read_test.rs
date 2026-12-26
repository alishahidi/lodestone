//! What becomes of a drop when Claude Code has read it. Claude Code is a fake one here.

mod common;

use common::{picture, rule, text, Setup};
use lodestone_domain::inbox::NOTHING_WISHED;
use lodestone_domain::{Addition, InboxKind, InboxState, RunKind};
use lodestone_inbox::{edit_proposal, Inbox, InboxError};
use lodestone_planner::run::PlanningEvent;
use lodestone_runner::fake::{FakeRunner, FakeScript};
use serde_json::{json, Value};

const NOTES: &str = "- Money is always in minor units, never doubles.\n- lunch at 12";

fn answers(proposals: &[Value]) -> FakeScript {
    let result = json!({
        "type": "result", "subtype": "success", "is_error": false, "session_id": "s",
        "total_cost_usd": 0.02, "usage": {"input_tokens": 900, "output_tokens": 100},
        "structured_output": {"proposals": proposals},
    });
    FakeScript::from_text(&result.to_string())
}

fn a_rule(title: &str, words: &str) -> Value {
    json!({
        "title": title,
        "adds": {"kind": "rule", "paths": [], "text": words, "projects": ["billing"]},
        "edits": [], "excerpt": "Money is always in minor units", "part": "notes.md",
        "confidence": "high", "question": "", "overlap": null,
    })
}

fn inbox(
    setup: &Setup,
    scripts: impl IntoIterator<Item = FakeScript>,
) -> (Inbox<FakeRunner>, FakeRunner) {
    let runner = FakeRunner::new(scripts);
    let inbox = Inbox::new(runner.clone(), setup.store.clone(), setup.dir.path());
    (inbox, runner)
}

#[tokio::test]
async fn a_drop_becomes_proposals() {
    let setup = Setup::new().await;
    let wrong = a_rule("Colours", "Use red.")
        .as_object()
        .cloned()
        .map(|mut p| {
            p.insert("excerpt".into(), json!("Everything is red"));
            Value::Object(p)
        })
        .unwrap();
    let (inbox, runner) = inbox(&setup, [answers(&[a_rule("Money", "Minor units."), wrong])]);
    let dropped = setup
        .dropped(vec![text("notes.md", NOTES), picture("chat.png", b"png")])
        .await;
    let read = inbox.read(&dropped.id, |_| {}).await.unwrap();
    assert_eq!(read.state, InboxState::ToReview);
    // One that is wrong does not cost another run, and the user hears of it.
    assert_eq!(read.notes[0], "Seen before.");
    assert!(
        read.notes[1].starts_with("\"Colours\" was left out: the words"),
        "{:?}",
        read.notes
    );
    let proposals = setup.store.list_proposals(&dropped.id).await.unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].draft.title, "Money");

    let spec = &runner.specs()[0];
    for words in [
        "L1, rule \"Java style\", for every project\nUse records",
        "- billing: Java, Spring\n",
        "- mobile\n",
        "<part name=\"notes.md\">\n- Money is",
        "<part name=\"chat.png\">see below</part>",
    ] {
        assert!(spec.prompt.contains(words), "{words}\n{}", spec.prompt);
    }
    assert_eq!(spec.attachments.len(), 1);
    // A stranger's text cannot make it do anything.
    let args = spec.to_args();
    let tools = args
        .iter()
        .position(|a| a == "--tools")
        .expect("tools are named");
    assert_eq!(args[tools + 1], "");
    assert_eq!(spec.model.as_deref(), Some("sonnet"));
    let used = setup.store.used_in_workspace(&setup.workspace.id, 0, 0);
    assert_eq!(used.await.unwrap().workspace, 1_000);

    let again = inbox.read(&dropped.id, |_| {}).await;
    assert!(matches!(again, Err(InboxError::ReadAlready)));
    assert_eq!(runner.specs().len(), 1);
}

#[tokio::test]
async fn nothing_worth_keeping_is_an_answer() {
    let setup = Setup::new().await;
    let (inbox, _) = inbox(&setup, [answers(&[])]);
    let dropped = setup.dropped(vec![text("notes.md", "lunch?")]).await;
    let read = inbox.read(&dropped.id, |_| {}).await.unwrap();
    assert!(read.notes[1].contains("nothing here"));
    // Nothing waits for the user, so what was dropped is not kept.
    assert_eq!(read.state, InboxState::Done);
}

#[tokio::test]
async fn a_secret_is_never_written() {
    let setup = Setup::new().await;
    let secret = "Use the key sk-live-4f9dA81bc7720e for tests.";
    let copied = a_rule("Keys", "Use [hidden] for tests.");
    let task = json!({
        "title": "Rotate the key", "edits": [], "excerpt": "sk-live-4f9dA81bc7720e",
        "adds": {"kind": "task", "project": "billing", "description": "Rotate it.", "done_when": []},
        "part": "chat.png", "confidence": "low", "question": "", "overlap": null,
    });
    let bad = [a_rule("Test key", secret), copied, task];
    let (inbox, _) = inbox(&setup, [answers(&bad)]);
    let dropped = setup
        .dropped(vec![text("notes.md", NOTES), picture("chat.png", b"png")])
        .await;
    let read = inbox.read(&dropped.id, |_| {}).await.unwrap();
    assert_eq!(read.notes.len(), 3, "{:?}", read.notes);
    let proposals = setup.store.list_proposals(&dropped.id).await.unwrap();
    assert_eq!(proposals.len(), 1);
    // The words of a picture are only seen after Claude Code has read it.
    assert_eq!(proposals[0].draft.excerpt, "[hidden]");
    assert!(!proposals[0].draft.is_quoted);
}

#[tokio::test]
async fn an_answer_without_any_use_is_asked_again_once() {
    let setup = Setup::new().await;
    let twin = || answers(&[a_rule("java style", "Use records.")]);
    let good = answers(&[a_rule("Money", "Minor units.")]);
    let (first, runner) = inbox(&setup, [twin(), good]);
    let dropped = setup
        .dropped(vec![text("notes.md", NOTES), picture("a.png", b"png")])
        .await;
    first.read(&dropped.id, |_| {}).await.unwrap();
    let specs = runner.specs();
    assert!(
        specs[1].prompt.contains("It would be the same file."),
        "{}",
        specs[1].prompt
    );
    assert_eq!(specs[1].attachments.len(), 1);

    let (second, _) = inbox(&setup, [twin(), twin(), answers(&[])]);
    let dropped = setup.dropped(vec![text("notes.md", NOTES)]).await;
    let why = second.read(&dropped.id, |_| {}).await.unwrap_err();
    assert!(why
        .to_string()
        .starts_with("Nothing that Claude Code proposed can be used:"));
    // It says why, and can be read again.
    let failed = setup.store.get_drop(&dropped.id).await.unwrap();
    assert_eq!(
        (failed.state, failed.problem),
        (InboxState::Unread, Some(why.to_string()))
    );
    let read = second.read(&dropped.id, |_| {}).await.unwrap();
    assert_eq!(read.problem, None);
}

#[tokio::test]
async fn what_the_user_stops_is_no_problem() {
    let setup = Setup::new().await;
    let slow = answers(&[]).with_delay(std::time::Duration::from_secs(20));
    let (inbox, _) = inbox(&setup, [slow]);
    let dropped = setup.dropped(vec![text("notes.md", NOTES)]).await;
    let stop = |event| {
        if let PlanningEvent::Started { canceller, .. } = event {
            canceller.cancel(lodestone_runner::CancelReason::User);
        }
    };
    assert!(inbox.read(&dropped.id, stop).await.is_err());
    let after = setup.store.get_drop(&dropped.id).await.unwrap();
    assert_eq!((after.state, after.problem), (InboxState::Unread, None));
}

#[tokio::test]
async fn a_workspace_at_its_limit_reads_nothing() {
    let setup = Setup::new().await;
    let (inbox, runner) = inbox(&setup, [answers(&[]), answers(&[])]);
    let first = setup.dropped(vec![text("notes.md", NOTES)]).await;
    inbox.read(&first.id, |_| {}).await.unwrap();
    let id = setup.workspace.id.as_str();
    let scope = lodestone_domain::BudgetScope::Workspace;
    setup
        .store
        .set_limit(scope, Some(id), Some(500))
        .await
        .unwrap();
    let dropped = setup.dropped(vec![text("notes.md", NOTES)]).await;
    let why = inbox.read(&dropped.id, |_| {}).await.unwrap_err();
    assert_eq!(runner.specs().len(), 1, "{why}");
    let blocked = setup.store.get_drop(&dropped.id).await.unwrap();
    assert_eq!(blocked.problem, Some(why.to_string()));
}

#[tokio::test]
async fn projects_with_one_name_and_a_large_library_are_told_apart() {
    let setup = Setup::new().await;
    let twin = setup.project("Billing", "").await;
    let key = setup.store.get_project(&twin).await.unwrap().key_prefix;
    let large = rule("Everything", &"word ".repeat(39_000));
    let large = setup.item(large).await;
    let off = setup.store.set_library_item_enabled(&large, false);
    off.await.unwrap();
    setup.item(rule("Second", &"more ".repeat(39_000))).await;
    setup.item(rule("After it", "Still shown.")).await;
    let name = format!("Billing ({key})");
    let mut task = a_rule("Money", "Minor units.");
    task["adds"]["projects"] = json!([name]);
    let (inbox, runner) = inbox(&setup, [answers(&[task])]);
    let dropped = setup.dropped(vec![text("notes.md", NOTES)]).await;
    inbox.read(&dropped.id, |_| {}).await.unwrap();
    let prompt = &runner.specs()[0].prompt;
    assert!(prompt.contains(&format!("- {name}\n")) && prompt.contains("Still shown."));
    assert!(prompt.contains("switched off\nword"));
    assert!(prompt.contains("Its text is too long to be shown here."));
    let proposal = setup
        .store
        .list_proposals(&dropped.id)
        .await
        .unwrap()
        .remove(0);
    let Addition::Item { projects, .. } = proposal.draft.adds else {
        panic!("it is a rule");
    };
    assert_eq!(projects, Some(vec![twin]));
    assert_eq!(RunKind::Propose.as_str(), "propose");
}

#[tokio::test]
async fn the_user_changes_a_proposal_before_accepting_it() {
    let setup = Setup::new().await;
    let (inbox, _) = inbox(&setup, [answers(&[a_rule("Money", "Minor units.")])]);
    let dropped = setup.dropped(vec![text("notes.md", NOTES)]).await;
    inbox.read(&dropped.id, |_| {}).await.unwrap();
    let old = setup
        .store
        .list_proposals(&dropped.id)
        .await
        .unwrap()
        .remove(0);
    let edit = |change: fn(&mut lodestone_domain::ProposalDraft)| {
        let mut new = old.draft.clone();
        change(&mut new);
        edit_proposal(&setup.store, &old.id, new)
    };
    let changed = edit(|d| {
        d.title = "Amounts".into();
        d.excerpt = "invented".into();
    });
    let changed = changed.await.unwrap();
    assert_eq!(changed.draft.title, "Amounts");
    assert_eq!(changed.draft.excerpt, old.draft.excerpt);
    for change in [
        |d: &mut lodestone_domain::ProposalDraft| d.title = "sk-live-4f9dA81bc7720e".into(),
        |d: &mut lodestone_domain::ProposalDraft| {
            d.adds = Addition::Decision {
                projects: vec!["p".into()],
                why: "The key is [hidden].".into(),
            }
        },
    ] {
        let why = edit(change).await.unwrap_err();
        assert!(why.to_string().contains("${NAME}"), "{why}");
    }
    let kept = setup.store.get_proposal(&old.id).await.unwrap();
    assert_eq!(kept.draft.title, "Amounts");
}

fn a_merge(removes: &[&str], excerpt: &str) -> Value {
    json!({
        "title": "Money once", "edits": [{"item": "L1", "old": "Use BigDecimal for money.", "new": "Money is minor units."}],
        "removes": removes, "excerpt": excerpt, "item": "L2", "confidence": "high", "question": "",
        "overlap": {"item": "L1", "why": "Both are about money.", "merge": "One stays."},
    })
}

#[tokio::test]
async fn the_library_itself_becomes_proposals() {
    let setup = Setup::new().await;
    let secret = "Money is minor units. The key is sk-live-4f9dA81bc7720e.";
    let money = setup.item(rule("Money", secret)).await;
    let merge = a_merge(&["L2"], "Money is minor units.");
    let invented = a_merge(&["L2"], "Money is gold.");
    let (inbox, runner) = inbox(&setup, [answers(&[merge, invented]), answers(&[])]);
    let ws = &setup.workspace.id;
    let dropped = setup.store.library_drop(ws).await.unwrap();
    let read = inbox.read(&dropped.id, |_| {}).await.unwrap();
    assert_eq!((read.state, read.proposals), (InboxState::ToReview, 1));
    assert_eq!(read.notes.len(), 1);
    assert!(
        read.notes[0].contains("not in the library."),
        "{:?}",
        read.notes
    );

    let spec = &runner.specs()[0];
    for words in [
        "L2, rule \"Money\", for every project",
        "- billing: Java, Spring",
    ] {
        assert!(spec.prompt.contains(words), "{words}");
    }
    assert!(!spec.prompt.contains("sk-live"));
    let args = spec.to_args();
    let tools = args.iter().position(|a| a == "--tools");
    assert_eq!(args[tools.expect("tools are named") + 1], "");

    setup
        .store
        .accept_open_proposals(&dropped.id)
        .await
        .unwrap();
    let stamp = setup.store.review_drop(&dropped.id).await.unwrap().stamp;
    setup.store.apply_drop(&dropped.id, &stamp).await.unwrap();
    let left = setup.store.list_library(ws).await.unwrap();
    assert!(left.iter().all(|i| i.id != money));
    assert!(left[0]
        .body
        .text()
        .unwrap()
        .contains("Money is minor units."));

    // A library that is in line has nothing to review.
    let again = setup.store.library_drop(ws).await.unwrap();
    assert_ne!(again.id, dropped.id);
    let read = inbox.read(&again.id, |_| {}).await.unwrap();
    assert_eq!(read.state, InboxState::Done);
    assert_eq!(
        read.notes,
        ["Claude Code found nothing that it would change."]
    );
}

#[tokio::test]
async fn an_item_that_was_not_read_is_not_removed() {
    let setup = Setup::new().await;
    setup.item(rule("Long", &"word ".repeat(39_999))).await;
    setup.item(rule("Longer", &"more ".repeat(39_000))).await;
    let mut merge = a_merge(&["L2"], "Use records");
    merge["removes"] = json!(["L3"]);
    let (inbox, runner) = inbox(&setup, [answers(&[merge, a_merge(&[], "Use records")])]);
    let dropped = setup.store.library_drop(&setup.workspace.id).await.unwrap();
    let read = inbox.read(&dropped.id, |_| {}).await.unwrap();
    assert_eq!(read.proposals, 1);
    assert!(read.notes[0].contains("no item"), "{:?}", read.notes);
    assert!(
        read.notes[1].contains("Not read: \"Long"),
        "{:?}",
        read.notes
    );
    assert!(!runner.specs()[0].prompt.contains("too long to be shown"));
}

#[tokio::test]
async fn a_wish_becomes_proposals_and_changes_nothing_by_itself() {
    let setup = Setup::new().await;
    let long = "Money is always in minor units, and never ever a double.";
    setup.item(rule("Money", long)).await;
    let shorter = json!({
        "title": "Money in fewer words", "adds": {"kind": "nothing"},
        "edits": [{"item": "L2", "old": long, "new": "Money is in minor units, never a double."}],
        "excerpt": "Make this rule shorter", "part": "Pasted text",
        "confidence": "high", "question": "", "overlap": null,
    });
    let (inbox, runner) = inbox(&setup, [answers(&[shorter]), answers(&[])]);
    let wish = vec![text("Pasted text", "Make this rule shorter.")];
    let dropped = setup.dropped_as(InboxKind::Wish, wish.clone()).await;
    let read = inbox.read(&dropped.id, |_| {}).await.unwrap();
    assert_eq!(
        (read.state, read.proposals),
        (InboxState::ToReview, 1),
        "{:?}",
        read.notes
    );
    let prompt = &runner.specs()[0].prompt;
    assert!(prompt.contains("<wish>") && prompt.contains("Make this rule shorter."));
    let library = setup.store.list_library(&setup.workspace.id).await.unwrap();
    assert!(library.iter().any(|item| item.body.text() == Some(long)));

    let nothing = setup.dropped_as(InboxKind::Wish, wish).await;
    let read = inbox.read(&nothing.id, |_| {}).await.unwrap();
    assert!(read.notes.iter().any(|n| n == NOTHING_WISHED));
}
