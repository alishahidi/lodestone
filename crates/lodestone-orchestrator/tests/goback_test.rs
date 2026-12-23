//! Going back to a checkpoint, and how the task goes on from there. Claude Code is a small script;
//! git is real.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::time::Duration;

use common::session::Work;
use common::{git, write};
use lodestone_domain::{
    BudgetScope, Checkpoint, CheckpointKind, GoBack, RunExitStatus, RunKind, Task, TaskStatus,
    Usage,
};
use lodestone_git::{Git, PlanBranch, Vcs};
use lodestone_orchestrator::recover::recover;
use lodestone_orchestrator::run::TaskError;
use lodestone_orchestrator::schedule::Scheduler;
use lodestone_store::NewTask;

/// Two steps, and then it waits.
const TWO_STEPS: &str = r#"
tool one Edit; echo "total, rate" > invoice.txt; result one
wait_for one
tool two Bash; mkdir -p src; echo two > src/two.txt; echo wrong > invoice.txt; result two
wait_for two
tool three Write; echo late > src/late.txt; result three
"#;
/// What goes on from there.
const FINISHES: &str = "tool four Write; mkdir -p src; echo four > src/four.txt; result four";

async fn back(work: &Work, to: &Checkpoint, how: GoBack) -> Result<Task, TaskError> {
    with_words(work, to, how, None).await
}

async fn with_words(
    work: &Work,
    to: &Checkpoint,
    how: GoBack,
    words: Option<&str>,
) -> Result<Task, TaskError> {
    let dir = work.setup.dir.path();
    let gone = work
        .scheduler
        .go_back(&Git, dir, &work.task.id, &to.id, how, words);
    gone.await
}

/// A task whose session made both steps and waits, with its three checkpoints.
async fn after_two_steps() -> (Work, Vec<Checkpoint>) {
    let work = Work::new(TWO_STEPS).await;
    work.start().await;
    work.has(2).await;
    work.go("one");
    let seen = work.has(3).await;
    work.is_at("two").await;
    (work, seen)
}

fn files_in(folder: &Path) -> Vec<(String, String)> {
    let names = git(folder, &["ls-files", "-co", "--exclude-standard"]);
    let there = names.lines().filter(|name| folder.join(name).exists());
    let text = |name| std::fs::read_to_string(folder.join(name)).expect("it is text");
    let mut files: Vec<_> = there.map(|name| (name.to_owned(), text(name))).collect();
    files.sort();
    files.dedup();
    files
}

fn text(work: &Work, file: &str) -> Option<String> {
    let text = std::fs::read_to_string(work.folder().join(file)).ok()?;
    Some(text.trim().to_owned())
}

/// The files that the plan's branch changed, and what is in one of them.
fn committed(work: &Work) -> String {
    let range = ["diff", "--name-only", "main", "lodestone/tasks"];
    git(work.setup.root(), &range)
}

fn on_branch(work: &Work, file: &str) -> String {
    git(
        work.setup.root(),
        &["show", &format!("lodestone/tasks:{file}")],
    )
}

async fn messages_heard(work: &Work) -> Vec<bool> {
    let all = work.setup.store.list_messages(&work.task.id).await;
    let all = all.expect("they can be read");
    all.iter().map(|m| m.heard_at.is_some()).collect()
}

#[tokio::test]
async fn the_same_session_goes_on_and_is_told_that_its_files_are_older() {
    let (work, seen) = after_two_steps().await;
    let task = back(&work, &seen[1], GoBack::Files).await.unwrap();
    assert_eq!(task.status, TaskStatus::Paused);
    let reason = "Its files are back at a checkpoint.";
    assert_eq!(task.status_reason.as_deref(), Some(reason));
    // The session is gone: nothing writes any more.
    work.go("two");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total, rate"));
    assert_eq!(text(&work, "src/two.txt"), None);
    assert_eq!(text(&work, "src/late.txt"), None);
    let all = work.seen().await;
    assert_eq!(all.len(), 4);
    assert_eq!(all[3].kind, CheckpointKind::Before);
    assert_eq!(all[3].message.as_deref(), Some("line-two"));
    assert_eq!(all[3].call, None);

    work.ended().await;
    work.plays(FINISHES);
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let (args, told) = work.asked(2);
    assert!(args.contains("--resume s"), "{args}");
    assert!(!args.contains("--fork-session") && !args.contains("--resume-session-at"));
    assert!(told.contains("were put back to how they were"), "{told}");
    assert!(told.contains("- invoice.txt: back to an earlier state"));
    assert!(told.contains("- src/two.txt: gone, it did not exist yet"));
    assert!(told.contains("Go on with the task where you stopped"));
    assert!(!told.contains("Totals need a rate."), "it knows its task");
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
    assert_eq!(on_branch(&work, "invoice.txt"), "total, rate");
    let left = work.setup.store.get_return(&work.task.id).await.unwrap();
    assert_eq!(left, None);
}

#[tokio::test]
async fn a_copy_of_the_session_goes_on_from_the_checkpoint_and_hears_later_messages_again() {
    let work = Work::new(&format!("wait_for begin\n{TWO_STEPS}")).await;
    let store = &work.setup.store;
    let id = &work.task.id;
    work.start().await;
    work.is_at("begin").await;
    let early = store.add_message(id, "Use cents.").await.unwrap();
    store.message_heard(&early.id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    work.go("begin");
    work.has(2).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    let late = store.add_message(id, "Round it up.").await.unwrap();
    store.message_heard(&late.id).await.unwrap();
    work.go("one");
    let seen = work.has(3).await;
    work.is_at("two").await;

    // What was said comes in lines of its own.
    let hears = "while read -r -t 1 more; do echo \"$more\" >> \"$here/said\"; done";
    work.plays(&format!("{hears}\n{FINISHES}"));
    let task = back(&work, &seen[1], GoBack::Fork).await.unwrap();
    assert_eq!(task.attempts, 0);
    assert!(matches!(
        task.status,
        TaskStatus::Ready | TaskStatus::InProgress
    ));
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let (args, told) = work.asked(2);
    let from = "--resume s --resume-session-at line-one --fork-session";
    assert!(args.contains(from), "{args}");
    assert!(
        told.contains(&format!("git diff {}", base_of(&work))),
        "{told}"
    );
    let said = std::fs::read_to_string(work.file("said")).unwrap();
    assert!(said.contains("Round it up."), "{said}");
    assert!(!said.contains("Use cents.") && !told.contains("Use cents."));
    assert_eq!(messages_heard(&work).await, [true, true]);
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
    let runs = work.setup.store.list_task_runs(id).await.unwrap();
    let names = runs.iter().filter(|r| r.kind == RunKind::Execute);
    let names: Vec<_> = names.map(|r| r.session_id.as_deref()).collect();
    assert_eq!(names, [Some("copy"), Some("s")], "the newest first");
}

/// The commit on that the task's work began.
fn base_of(work: &Work) -> String {
    git(work.setup.root(), &["rev-parse", "main"])
}

#[tokio::test]
async fn a_new_session_starts_with_other_words_on_the_files_of_the_checkpoint() {
    let (work, seen) = after_two_steps().await;
    work.plays(FINISHES);
    for (words, said) in [
        ("  ", "Say what the task is."),
        (&*"x".repeat(4001), "at most 4000"),
    ] {
        let refused = with_words(&work, &seen[1], GoBack::Retry, Some(words)).await;
        assert!(refused.unwrap_err().to_string().contains(said));
    }
    assert_eq!(
        work.task().await.status,
        TaskStatus::InProgress,
        "it was left alone"
    );
    let words = Some("Totals need a rate in percent.");
    let task = with_words(&work, &seen[1], GoBack::Retry, words)
        .await
        .unwrap();
    assert_eq!(task.description, "Totals need a rate in percent.");
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let (args, told) = work.asked(2);
    assert!(!args.contains("--resume"), "{args}");
    assert!(told.contains("Totals need a rate in percent."), "{told}");
    assert!(told.contains("An earlier session has begun this task already"));
    assert!(told.contains(&format!("git diff {}", base_of(&work))));
    assert!(!told.contains("refused"));
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

#[tokio::test]
async fn at_the_start_there_is_nothing_to_copy_and_nothing_to_look_at() {
    let (work, seen) = after_two_steps().await;
    work.plays(FINISHES);
    back(&work, &seen[0], GoBack::Fork).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let (args, told) = work.asked(2);
    assert!(!args.contains("--resume"), "{args}");
    assert!(told.contains("Totals need a rate."));
    assert!(!told.contains("An earlier session"), "{told}");
    assert_eq!(committed(&work), "src/four.txt");
}

#[tokio::test]
async fn going_forward_again_brings_every_file_back_and_the_list_covers_both_ways() {
    let (work, seen) = after_two_steps().await;
    let before = files_in(&work.folder());
    back(&work, &seen[0], GoBack::Files).await.unwrap();
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total"));
    let all = work.seen().await;
    back(&work, &all[3], GoBack::Files).await.unwrap();
    assert_eq!(files_in(&work.folder()), before);
    assert_eq!(work.seen().await.len(), 4, "nothing new was there to keep");

    // By hand, and then once more: this is kept too.
    write(&work.folder(), "src/hand.txt", "by hand\n");
    back(&work, &all[1], GoBack::Files).await.unwrap();
    let all = work.seen().await;
    assert_eq!(all.len(), 5);
    assert_eq!(work.read(&all[4], "src/hand.txt"), "by hand");
    work.ended().await;
    work.plays(FINISHES);
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    work.ended().await;
    let (_, told) = work.asked(2);
    assert!(
        told.contains("- invoice.txt: back to an earlier state"),
        "{told}"
    );
    assert!(told.contains("- src/two.txt: gone"), "{told}");
    assert!(!told.contains("hand.txt"), "it never saw that: {told}");
}

#[tokio::test]
async fn of_two_clicks_at_once_each_is_done_or_refused_and_the_files_fit() {
    let (work, seen) = after_two_steps().await;
    let one = back(&work, &seen[1], GoBack::Files);
    let two = back(&work, &seen[0], GoBack::Files);
    let (one, two) = tokio::join!(one, two);
    assert!(one.is_ok(), "{one:?}");
    let why = two.unwrap_err().to_string();
    assert!(why.contains("goes back to a checkpoint already"), "{why}");
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total, rate"));
    assert_eq!(text(&work, "src/two.txt"), None);
    assert_eq!(work.task().await.status, TaskStatus::Paused);
}

#[tokio::test]
async fn a_task_goes_back_while_it_is_checked_and_after_it_needed_a_person() {
    let work = Work::new(TWO_STEPS).await;
    // The check waits until the test lets it go on.
    let mut settings = work.setup.project.settings.clone();
    let here = work.setup.dir.path().display().to_string();
    let check = format!("touch {here}/at-check; until [ -e {here}/go-check ]; do sleep 0.01; done");
    settings.verify.test = Some(check);
    settings.max_attempts = 1;
    let store = &work.setup.store;
    let project = &work.setup.project.id;
    store
        .update_project_settings(project, &settings)
        .await
        .unwrap();
    // The first one runs before the work, on the files as they were.
    work.go("check");
    work.start().await;
    work.has(2).await;
    work.go("one");
    let seen = work.has(3).await;
    work.is_at("two").await;
    for file in ["go-check", "at-check"] {
        std::fs::remove_file(work.file(file)).unwrap();
    }
    work.go("two");
    work.is_at("check").await;
    assert_eq!(work.task().await.status, TaskStatus::Verifying);
    let task = back(&work, &seen[1], GoBack::Files).await.unwrap();
    assert_eq!((task.status, task.commit_sha), (TaskStatus::Paused, None));
    assert_eq!(text(&work, "src/late.txt"), None);
    assert_eq!(
        committed_branch(&work),
        "",
        "nothing was brought to the branch"
    );
    work.ended().await;

    // Now it is refused, and goes back from there.
    work.go("check");
    work.plays(FINISHES);
    write(work.setup.dir.path(), "refuse", "");
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::NeedsHuman);
    assert_eq!(text(&work, "src/four.txt").as_deref(), Some("four"));
    let task = back(&work, &seen[1], GoBack::Fork).await.unwrap();
    assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
    assert_eq!(text(&work, "src/four.txt"), None);
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

fn committed_branch(work: &Work) -> String {
    let range = ["log", "--format=%s", "main..lodestone/tasks"];
    git(work.setup.root(), &range)
}

#[tokio::test]
async fn a_base_that_moved_on_goes_back_too_and_the_other_work_stays() {
    let (work, seen) = after_two_steps().await;
    let folder = work.folder();
    // Another task was finished, and the folder of this one stands on it now.
    let root = work.setup.root();
    let old = Git.open_worktree(root, &folder).await.unwrap().unwrap();
    let other = work.file("other");
    let other = Git.add_worktree(root, &other, &old.base).await.unwrap();
    write(&other.path, "notes.md", "notes\n");
    Git.collect(&other).await.unwrap();
    Git.commit(&other, "Write notes").await.unwrap();
    let branch = PlanBranch::new("lodestone/tasks").unwrap();
    back(&work, &seen[2], GoBack::Files).await.unwrap();
    Git.collect(&old).await.unwrap();
    Git.commit(&old, "Add a rate").await.unwrap();
    Git.merge(root, &other, &branch).await.unwrap();
    Git.merge(root, &old, &branch).await.unwrap();
    assert!(folder.join("notes.md").exists());

    back(&work, &seen[1], GoBack::Files).await.unwrap();
    assert!(!folder.join("notes.md").exists());
    let now = Git.open_worktree(root, &folder).await.unwrap().unwrap();
    assert_eq!(now.base, old.base);
    work.ended().await;
    work.plays(FINISHES);
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(committed(&work), "invoice.txt\nnotes.md\nsrc/four.txt");
    assert_eq!(on_branch(&work, "invoice.txt"), "total, rate");
}

#[tokio::test]
async fn lodestone_may_be_closed_before_it_goes_on() {
    for how in [GoBack::Files, GoBack::Fork] {
        let (mut work, seen) = after_two_steps().await;
        work.scheduler.pause(&work.setup.project.id).await.unwrap();
        back(&work, &seen[1], how).await.unwrap();
        work.ended().await;
        // It was closed before everything was put back, and somebody left a file.
        let (store, id) = (&work.setup.store, &work.task.id);
        let mut unfinished = store.get_return(id).await.unwrap().unwrap();
        unfinished.put_back = false;
        store.begin_return(&unfinished, None).await.unwrap();
        write(&work.folder(), "src/two.txt", "half\n");
        recover(store, &Git, work.setup.dir.path()).await.unwrap();
        assert_eq!(text(&work, "src/two.txt"), None);
        assert!(store.get_return(id).await.unwrap().unwrap().put_back);

        work.scheduler = Scheduler::new(work.setup.store.clone());
        work.plays(FINISHES);
        if how == GoBack::Files {
            assert_eq!(work.task().await.status, TaskStatus::Paused);
            work.scheduler.resume_task(&work.task.id).await.unwrap();
            // Once more, before it starts.
            recover(&work.setup.store, &Git, work.setup.dir.path())
                .await
                .unwrap();
        }
        assert_eq!(work.seen().await.len(), 4, "they are still shown");
        work.start().await;
        assert_eq!(work.ended().await.status, TaskStatus::Done);
        assert!(work.asked(2).0.contains("--resume s"));
        assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
        assert_eq!(on_branch(&work, "invoice.txt"), "total, rate");
    }
}

/// Refuses to go on with a session as the real one does, and begins a new one.
fn cannot(how: &str) -> String {
    let goes =
        format!("begins\n{FINISHES}\necho \"{{$end,\\\"result\\\":\\\"Added the rate.\\\"}}\"\n");
    format!("case \"$*\" in *--resume*)\n{how}\nesac\n{goes}")
}

#[tokio::test]
async fn a_new_session_takes_over_when_the_old_one_cannot_go_on_there() {
    let error = |what: &str| {
        format!(
            r#"echo '{{"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"session_id":"useless","total_cost_usd":0,"usage":{{"input_tokens":0,"output_tokens":0}},"errors":["{what}"]}}'; exit 1"#
        )
    };
    let unknown = error("No message found with message.uuid of: line-one");
    let gone = error("No conversation found with session ID: s");
    let option = "echo \"error: unknown option '--resume-session-at'\" >&2; exit 1";
    for (how, fails) in [
        (GoBack::Fork, unknown.as_str()),
        (GoBack::Fork, option),
        (GoBack::Files, gone.as_str()),
    ] {
        let (work, seen) = after_two_steps().await;
        back(&work, &seen[1], how).await.unwrap();
        work.ended().await;
        work.plays_raw(&cannot(fails));
        if how == GoBack::Files {
            work.scheduler.resume_task(&work.task.id).await.unwrap();
        }
        work.start().await;
        let task = work.ended().await;
        assert_eq!(
            (task.status, task.attempts),
            (TaskStatus::Done, 1),
            "{fails}"
        );
        let (args, told) = work.asked(3);
        assert!(!args.contains("--resume"), "{args}");
        assert!(told.contains("Totals need a rate."), "{told}");
        assert!(told.contains("An earlier session has begun this task already"));
        assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
        let runs = work.setup.store.list_task_runs(&task.id).await.unwrap();
        let runs: Vec<_> = runs.iter().filter(|r| r.kind == RunKind::Execute).collect();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].exit_status, RunExitStatus::Failed);
        assert_eq!(runs[1].session_id, None, "that name is the name of nothing");
    }
}

#[tokio::test]
async fn trouble_before_the_session_begins_does_not_lose_the_files() {
    let (work, seen) = after_two_steps().await;
    back(&work, &seen[1], GoBack::Fork).await.unwrap();
    work.ended().await;
    // It says so in words, as the real one does without a connection.
    work.plays_raw(
        r#"begins
echo '{"type":"assistant","message":{"id":"m","content":[{"type":"text","text":"API Error: no connection"}]},"parent_tool_use_id":null,"uuid":"e"}'
echo '{"type":"result","subtype":"success","is_error":true,"session_id":"copy","result":"API Error: no connection","total_cost_usd":0,"usage":{"input_tokens":0,"output_tokens":0}}'
exit 1
"#,
    );
    work.start().await;
    let task = work.ended().await;
    assert_eq!((task.status, task.attempts), (TaskStatus::Ready, 0));
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total, rate"));
    work.plays(FINISHES);
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let (args, _) = work.asked(3);
    assert!(
        args.contains("--resume s --resume-session-at line-one"),
        "{args}"
    );
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

#[tokio::test]
async fn trying_again_skipping_and_accepting_forget_the_way_back() {
    for what in ["retry", "skip", "accept"] {
        let (work, seen) = after_two_steps().await;
        back(&work, &seen[1], GoBack::Files).await.unwrap();
        work.ended().await;
        let (tasks, id) = (&work.scheduler, &work.task.id);
        tasks.cancel_task(id, "").await.unwrap();
        let dir = work.setup.dir.path();
        let done = match what {
            "retry" => tasks.retry(id, "").await,
            "skip" => tasks.skip(&Git, dir, id).await,
            _ => tasks.accept(&Git, dir, id).await,
        };
        done.unwrap();
        let left = work.setup.store.get_return(id).await.unwrap();
        assert_eq!(left, None, "{what}");
        match what {
            "retry" => {
                work.plays(FINISHES);
                work.start().await;
                work.ended().await;
                assert!(!work.asked(2).0.contains("--resume"));
                assert_eq!(committed(&work), "src/four.txt", "from nothing");
            }
            "skip" => {}
            _ => assert_eq!(committed(&work), "invoice.txt"),
        }
    }
}

#[tokio::test]
async fn what_cannot_go_back_says_why() {
    let (work, seen) = after_two_steps().await;
    let mut other = seen[1].clone();
    other.id = "no-such".into();
    let refused = back(&work, &other, GoBack::Files).await;
    let why = refused.unwrap_err().to_string();
    assert!(
        why.contains("This checkpoint is not there any more."),
        "{why}"
    );
    assert_eq!(work.task().await.status, TaskStatus::InProgress);
    work.go("two");
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    let refused = back(&work, &seen[1], GoBack::Files).await;
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("cannot go back: it is done"), "{why}");
}

#[tokio::test]
async fn files_that_git_does_not_have_any_more_change_nothing() {
    let (work, seen) = after_two_steps().await;
    let folder = work.folder();
    let before = files_in(&folder);
    let gone = &seen[1].commit_sha;
    let name = format!("refs/worktree/lodestone-checkpoint/{gone}");
    git(&folder, &["update-ref", "-d", &name]);
    let object = git(&folder, &["rev-parse", "--git-path", "objects"]);
    let object = folder.join(object).join(&gone[..2]).join(&gone[2..]);
    std::fs::remove_file(object).unwrap();

    back(&work, &seen[1], GoBack::Files).await.unwrap_err();
    assert_eq!(files_in(&folder), before);
    let task = work.task().await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    let why = task.status_reason.unwrap();
    let said = "Its session was ended, but its files did not go back.";
    assert!(why.starts_with(said), "{why}");
    assert_eq!(work.setup.store.get_return(&task.id).await.unwrap(), None);
    // Another one still works.
    back(&work, &seen[0], GoBack::Files).await.unwrap();
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total"));
}

#[tokio::test]
async fn a_session_that_had_begun_is_not_replaced() {
    let (work, seen) = after_two_steps().await;
    back(&work, &seen[1], GoBack::Files).await.unwrap();
    work.ended().await;
    work.plays_raw(
        r#"begins
tool four Read; result four; sleep 0.3
echo '{"type":"result","subtype":"error_during_execution","is_error":true,"session_id":"s","total_cost_usd":0.01,"usage":{"input_tokens":1,"output_tokens":1},"errors":["No conversation found"]}'
exit 1
"#,
    );
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Ready);
    assert!(!work.file("args-3").exists(), "it went on as itself");
}

#[tokio::test]
async fn a_copy_from_where_files_were_older_is_told_so() {
    // Both steps, then back to the first one, and the same session goes on from there.
    let (work, seen) = after_two_steps().await;
    back(&work, &seen[1], GoBack::Files).await.unwrap();
    work.ended().await;
    work.plays(
        "tool four Write; mkdir -p src; echo four > src/four.txt; result four\nwait_for four",
    );
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    work.is_at("four").await;
    let all = work.has(6).await;
    // The start of the second part: the files of step one, and a conversation that has step two.
    let start = &all[4];
    assert_eq!(start.kind, CheckpointKind::Start);
    assert_eq!(start.message.as_deref(), Some("line-two"));
    work.plays(FINISHES);
    back(&work, start, GoBack::Fork).await.unwrap();
    work.start().await;
    work.ended().await;
    let (args, told) = work.asked(3);
    assert!(args.contains("--resume-session-at line-two"), "{args}");
    assert!(
        told.contains("src/two.txt"),
        "it remembers a file that is gone: {told}"
    );
}

#[tokio::test]
async fn an_ignored_file_comes_back_also_after_two_ways_back() {
    let steps = r#"
tool one Edit; mkdir -p src; echo "src/keep.log" > .gitignore; echo mine > src/keep.log; result one
wait_for one
tool two Edit; echo two > src/two.txt; result two
wait_for two
"#;
    let work = Work::new(steps).await;
    work.start().await;
    work.has(2).await;
    work.go("one");
    let seen = work.has(3).await;
    work.is_at("two").await;
    // Commits of the same second can be one and the same.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    back(&work, &seen[1], GoBack::Files).await.unwrap();
    assert_eq!(text(&work, "src/keep.log").as_deref(), Some("mine"));
    // It was not ignored at the start, so it is taken away there, and kept for the way forward.
    back(&work, &seen[0], GoBack::Files).await.unwrap();
    back(&work, &seen[1], GoBack::Files).await.unwrap();
    assert_eq!(text(&work, "src/keep.log").as_deref(), Some("mine"));
}

#[tokio::test]
async fn words_for_a_task_that_is_ready_do_not_lose_where_it_goes_on() {
    let (work, seen) = after_two_steps().await;
    work.scheduler.pause(&work.setup.project.id).await.unwrap();
    back(&work, &seen[1], GoBack::Fork).await.unwrap();
    work.ended().await;
    let id = &work.task.id;
    let ready = work.scheduler.retry(id, "Use cents.").await.unwrap();
    assert_eq!(ready.status, TaskStatus::Ready);
    // Without words nothing changes.
    work.scheduler.retry(id, "").await.unwrap();
    // It says that it has read each, as the real one does.
    let hears = r#"while read -r -t 1 more; do
  echo "$more" >> "$here/said"; echo "${more%\}},\"isReplay\":true}"
done"#;
    work.plays(&format!("{hears}\n{FINISHES}"));
    work.start().await;
    work.until(|| work.file("args-2").exists()).await;
    let said = || std::fs::read_to_string(work.file("said")).unwrap_or_default();
    work.until(|| said().contains("Use cents.")).await;
    assert!(work.asked(2).0.contains("--fork-session"));
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(on_branch(&work, "invoice.txt"), "total, rate");
}

#[tokio::test]
async fn a_copy_that_goes_forward_again_is_told_what_it_does_not_know() {
    let (work, seen) = after_two_steps().await;
    let says = r#"echo '{"type":"assistant","message":{"id":"m","content":[{"type":"text","text":"I look at it."}]},"parent_tool_use_id":null,"uuid":"e"}'"#;
    work.plays_raw(&format!("begins\n{says}\nwait_for copy\nuntil_paused\n"));
    back(&work, &seen[1], GoBack::Fork).await.unwrap();
    work.start().await;
    work.is_at("copy").await;
    let id = &work.task.id;
    work.scheduler.pause_task(id).await.unwrap();
    work.go("copy");
    work.ended().await;
    assert_eq!(work.task().await.status, TaskStatus::Paused);
    // Paused before its first step, so it knows only the first one of the other session.
    back(&work, &seen[2], GoBack::Files).await.unwrap();
    work.plays(FINISHES);
    work.scheduler.resume_task(id).await.unwrap();
    work.start().await;
    work.ended().await;
    let (args, told) = work.asked(3);
    assert!(args.contains("--resume copy"), "{args}");
    assert!(told.contains("- src/two.txt: there now"), "{told}");
    assert!(told.contains("- invoice.txt: "), "{told}");
}

#[tokio::test]
async fn nobody_else_decides_about_a_task_while_it_goes_back() {
    let (work, seen) = after_two_steps().await;
    let (tasks, id) = (&work.scheduler, &work.task.id);
    let ended = std::cell::Cell::new(false);
    let gone = async {
        let gone = back(&work, &seen[1], GoBack::Files).await;
        ended.set(true);
        gone
    };
    let others = async {
        let why = tasks.cancel_task(id, "").await.unwrap_err().to_string();
        assert!(why.contains("goes back to a checkpoint"), "{why}");
        let why = tasks.resume_task(id).await.unwrap_err().to_string();
        assert!(why.contains("goes back to a checkpoint"), "{why}");
        // Also in the moment after its session has ended.
        while !ended.get() {
            let tried = tasks.retry(id, "").await;
            assert!(tried.is_err() || ended.get(), "{tried:?}");
            tokio::task::yield_now().await;
        }
    };
    let (gone, ()) = tokio::join!(gone, others);
    assert_eq!(gone.unwrap().status, TaskStatus::Paused);
}

/// The files of a task as they are when Lodestone was closed in the middle of the way back.
async fn half_way(work: &Work) {
    let store = &work.setup.store;
    let back = store.get_return(&work.task.id).await;
    let mut half = back.expect("it can be read").expect("it went back");
    half.put_back = false;
    let noted = store.begin_return(&half, None).await;
    noted.expect("the test can be set up");
    write(&work.folder(), "src/two.txt", "half\n");
}

#[tokio::test]
async fn files_that_are_only_half_back_are_never_taken_as_done() {
    let (work, seen) = after_two_steps().await;
    back(&work, &seen[1], GoBack::Files).await.unwrap();
    work.ended().await;
    half_way(&work).await;
    let (dir, id) = (work.setup.dir.path(), &work.task.id);
    let refused = work.scheduler.accept(&Git, dir, id).await;
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("files of two checkpoints"), "{why}");
    assert_eq!(committed_branch(&work), "");

    // It finishes that before its session goes on.
    work.plays(FINISHES);
    work.scheduler.resume_task(id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

#[tokio::test]
async fn a_task_over_its_budget_waits_where_its_files_went_back_to() {
    let (work, seen) = after_two_steps().await;
    back(&work, &seen[1], GoBack::Fork).await.unwrap();
    work.scheduler.stop(&work.setup.project.id).await.unwrap();
    work.ended().await;
    let (store, project) = (&work.setup.store, &work.setup.project.id);
    let limit = |tokens| store.set_limit(BudgetScope::Task, Some(project), tokens);
    // What the session used is not known: it was ended. So say it.
    let run = &store.list_task_runs(&work.task.id).await.unwrap()[0];
    let used = Usage {
        input_tokens: 100,
        ..Default::default()
    };
    store.set_run_usage(&run.id, &used).await.unwrap();
    limit(Some(50)).await.unwrap();
    work.start().await;
    let paused = work.ended().await;
    assert_eq!(paused.status, TaskStatus::Paused);
    assert!(paused.status_reason.unwrap().contains("the budget"));
    limit(None).await.unwrap();
    work.plays(FINISHES);
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    work.start().await;
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert!(work.asked(2).0.contains("--fork-session"));
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

#[tokio::test]
async fn in_a_plan_only_the_one_task_goes_back() {
    let steps = format!(
        r#"case "$prompt" in
*"Write the notes"*) mkdir -p notes
  tool notes Write; echo notes > notes/a.md; result notes; wait_for notes ;;
*"Write the guide"*) mkdir -p guide
  tool guide Write; cat invoice.txt src/four.txt > guide/a.md; result guide ;;
*"put back"*) {FINISHES} ;;
*) {TWO_STEPS} ;;
esac"#
    );
    let work = Work::new(&steps).await;
    let (store, project) = (&work.setup.store, &work.setup.project);
    let mut settings = project.settings.clone();
    settings.concurrency = 2;
    let set = store.update_project_settings(&project.id, &settings);
    set.await.unwrap();
    let new = |what: &str, needs: &[&Task]| NewTask {
        project_id: project.id.clone(),
        title: format!("Write the {what}"),
        scope_paths: vec![format!("{what}/**")],
        acceptance_criteria: vec!["It is there".into()],
        depends_on: needs.iter().map(|t| t.id.clone()).collect(),
        ..Default::default()
    };
    let notes = store.create_task(&new("notes", &[])).await.unwrap();
    let guide = new("guide", &[&work.task]);
    let guide = store.create_task(&guide).await.unwrap();
    let status = |task: &Task| {
        let id = task.id.clone();
        async move { store.get_task(&id).await.unwrap().status }
    };
    work.start().await;
    work.has(2).await;
    work.go("one");
    let seen = work.has(3).await;
    work.is_at("notes").await;
    work.is_at("two").await;

    let gone = back(&work, &seen[1], GoBack::Files).await.unwrap();
    assert_eq!(gone.status, TaskStatus::Paused);
    assert_eq!(status(&notes).await, TaskStatus::InProgress);
    assert_eq!(status(&guide).await, TaskStatus::Todo);
    // The project still runs, so it goes on at once.
    work.scheduler.resume_task(&work.task.id).await.unwrap();
    for _ in 0..2000 {
        if status(&guide).await == TaskStatus::Done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(status(&guide).await, TaskStatus::Done);
    assert_eq!(status(&notes).await, TaskStatus::InProgress);
    work.go("notes");
    assert_eq!(work.ended().await.status, TaskStatus::Done);
    assert_eq!(status(&notes).await, TaskStatus::Done);
    let files = "guide/a.md\ninvoice.txt\nnotes/a.md\nsrc/four.txt";
    assert_eq!(committed(&work), files);
    // What waited for it began with its files.
    assert_eq!(on_branch(&work, "guide/a.md"), "total, rate\nfour");
}

#[tokio::test]
async fn a_session_that_is_gone_does_not_lose_the_work_of_a_paused_task() {
    let work = Work::new(
        "tool one Edit; echo \"total, rate\" > invoice.txt; result one\nwait_for one\nuntil_paused",
    )
    .await;
    work.start().await;
    work.has(2).await;
    let id = &work.task.id;
    work.scheduler.pause_task(id).await.unwrap();
    work.go("one");
    assert_eq!(work.ended().await.status, TaskStatus::Paused);
    let gone = r#"echo '{"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"session_id":"useless","total_cost_usd":0,"usage":{"input_tokens":0,"output_tokens":0},"errors":["No conversation found with session ID: s"]}'; exit 1"#;
    work.plays_raw(&cannot(gone));
    work.scheduler.resume_task(id).await.unwrap();
    work.start().await;
    let task = work.ended().await;
    assert_eq!((task.status, task.attempts), (TaskStatus::Done, 1));
    let (args, told) = work.asked(3);
    assert!(!args.contains("--resume"), "{args}");
    assert!(told.contains("An earlier session has begun this task already"));
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

#[tokio::test]
async fn work_that_ended_while_it_was_paused_is_corrected_and_not_made_again() {
    // The pause comes too late for this session: it is done with its work.
    let steps = "tool one Edit; echo \"total, rate\" > invoice.txt; result one\nwait_for one";
    let mut work = Work::new(steps).await;
    write(work.setup.dir.path(), "refuse", "");
    work.start().await;
    work.has(2).await;
    let id = work.task.id.clone();
    work.scheduler.pause_task(&id).await.unwrap();
    work.go("one");
    let paused = work.ended().await;
    assert_eq!((paused.status, paused.attempts), (TaskStatus::Paused, 1));
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total, rate"));
    work.scheduler.resume_task(&id).await.unwrap();
    // Killed before it went on.
    let store = work.setup.store.clone();
    for to in [TaskStatus::Ready, TaskStatus::InProgress] {
        store.set_task_status(&id, to, None).await.unwrap();
    }
    recover(&store, &Git, work.setup.dir.path()).await.unwrap();
    work.scheduler = Scheduler::new(store);
    work.plays(FINISHES);
    work.start().await;
    let done = work.ended().await;
    assert_eq!((done.status, done.attempts), (TaskStatus::Done, 2));
    let (args, told) = work.asked(2);
    assert!(!args.contains("--resume"), "{args}");
    assert!(told.contains("git diff"), "{told}");
    assert_eq!(committed(&work), "invoice.txt\nsrc/four.txt");
}

#[tokio::test]
async fn a_message_that_is_never_read_does_not_cost_the_work() {
    let work =
        Work::new("tool one Edit; echo \"total, rate\" > invoice.txt; result one\nwait_for one")
            .await;
    work.start().await;
    work.has(2).await;
    let id = &work.task.id;
    // This Claude Code never says that it read something.
    work.scheduler.say(id, "Use cents.").await.unwrap();
    work.go("one");
    let task = work.ended().await;
    assert_eq!(task.status, TaskStatus::NeedsHuman);
    let why = task.status_reason.unwrap();
    assert!(why.contains("did not read what you said"), "{why}");
    assert_eq!(text(&work, "invoice.txt").as_deref(), Some("total, rate"));
    assert!(work.file("args-5").exists() && !work.file("args-6").exists());
}
