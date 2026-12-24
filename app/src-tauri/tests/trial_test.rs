//! Makes invented projects to try the real desktop window with, apart from the user's own data:
//! `LODESTONE_TRIAL=/folder cargo test -p lodestone-app --test trial_test -- --ignored`. How to open the window with
//! them is in `docs/development/getting-started.md`.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use lodestone_app_lib::commands::{links, project, workspace};
use lodestone_app_lib::state::AppState;
use lodestone_domain::inbox::LinkKind;
use lodestone_domain::links::LinkDraft;
use lodestone_domain::{
    BudgetScope, ItemBody, Project, ProjectStatus, RunExitStatus, RunKind, Task, TaskStatus, Usage,
};
use lodestone_store::{ItemDraft, NewMilestone, NewRun, NewTask, Store, DB_FILE_NAME};
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Manager, State};

/// The name of the app's folder inside `XDG_DATA_HOME`.
const APP: &str = "dev.lodestone.app";

const BILLING: [(&str, &str); 4] = [
    ("README.md", "# billing-api\n\nAdds up invoices. All amounts are whole cents.\n"),
    ("invoice.py", "def total(lines):\n    \"\"\"The sum of an invoice, in cents.\"\"\"\n    return sum(l[\"cents\"] * l[\"count\"] for l in lines)\n\n\ndef line_json(title, cents):\n    \"\"\"What GET /invoices returns for one line.\"\"\"\n    return {\"title\": title, \"amountMinor\": cents}\n"),
    ("test_invoice.py", "from invoice import line_json, total\n\n\ndef test_total():\n    assert total([{\"cents\": 250, \"count\": 2}]) == 500\n\n\ndef test_line():\n    assert line_json(\"Paper\", 1250) == {\"title\": \"Paper\", \"amountMinor\": 1250}\n"),
    ("docs/rounding.md", "# Rounding\n\nFractions of a cent are rounded half up.\n"),
];
const SHARED: [(&str, &str); 3] = [
    ("package.json", "{\n  \"name\": \"@acme/money\",\n  \"version\": \"1.0.0\",\n  \"type\": \"module\",\n  \"exports\": \"./money.js\",\n  \"scripts\": { \"test\": \"node --test\" }\n}\n"),
    ("money.js", "/** Shows cents as euros: 1250 becomes \"12.50 EUR\". */\nexport const show = (cents) => `${(cents / 100).toFixed(2)} EUR`;\n"),
    ("money.test.js", "import assert from \"node:assert\";\nimport test from \"node:test\";\nimport { show } from \"./money.js\";\n\ntest(\"shows euros\", () => assert.equal(show(1250), \"12.50 EUR\"));\n"),
];
const WEB: [(&str, &str); 4] = [
    ("package.json", "{\n  \"name\": \"web-app\",\n  \"type\": \"module\",\n  \"scripts\": { \"test\": \"node --test\" }\n}\n"),
    ("table.js", "/** One row of the table. `line` comes from billing-api, and `show` from @acme/money. */\nexport const row = (line, show) => `${line.title}: ${show(line.amountMinor)}`;\n"),
    ("table.test.js", "import assert from \"node:assert\";\nimport test from \"node:test\";\nimport { row } from \"./table.js\";\n\nconst show = (cents) => `${(cents / 100).toFixed(2)} EUR`;\n\ntest(\"a row\", () => assert.equal(row({ title: \"Paper\", amountMinor: 1250 }, show), \"Paper: 12.50 EUR\"));\n"),
    ("index.html", "<!doctype html>\n<html lang=\"en\">\n  <title>Acme invoices</title>\n  <h1>Invoices</h1>\n  <table id=\"lines\"></table>\n</html>\n"),
];

/// The trial data in the making.
struct Trial {
    app: App<MockRuntime>,
    projects: PathBuf,
    workspace: String,
}

fn git(folder: &Path, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(folder).status();
    assert!(done.expect("git runs").success(), "git {args:?}");
}

impl Trial {
    fn state(&self) -> State<'_, AppState> {
        self.app.state()
    }

    fn store(&self) -> Store {
        self.state().store.clone()
    }

    async fn project(&self, name: &str, files: &[(&str, &str)]) -> Project {
        let folder = self.projects.join(name);
        for (file, text) in files {
            let path = folder.join(file);
            std::fs::create_dir_all(path.parent().expect("a file has a folder"))
                .expect("it can be made");
            std::fs::write(path, text).expect("it can be made");
        }
        git(&folder, &["init", "--quiet", "--initial-branch=main"]);
        git(&folder, &["config", "user.name", "Acme Developer"]);
        git(&folder, &["config", "user.email", "dev@acme.example"]);
        git(&folder, &["add", "."]);
        git(&folder, &["commit", "--quiet", "-m", "Begin"]);
        let input = project::CreateProjectInput {
            workspace_id: self.workspace.clone(),
            name: name.into(),
            root_path: folder.display().to_string(),
            stack_hint: String::new(),
        };
        let made = project::project_create(self.state(), input).await;
        made.expect("it can be made")
    }

    async fn link(&self, from: &Project, to: &Project, kind: LinkKind, title: &str, note: &str) {
        let link = LinkDraft {
            from_id: from.id.clone(),
            to_id: to.id.clone(),
            kind,
            title: title.into(),
            note: note.into(),
            task_ids: vec![],
        };
        links::link_create(self.state(), link)
            .await
            .expect("it can be made");
    }

    /// Notes a run of a task as if Claude Code had worked on it.
    async fn ran(&self, task: &Task, kind: RunKind, status: RunExitStatus, tokens: i64) {
        let new = NewRun {
            project_id: task.project_id.clone(),
            task_id: Some(task.id.clone()),
            kind,
            model: "sonnet".into(),
            log_path: None,
            packet: None,
        };
        let run = self.store().create_run(&new).await.expect("it can be made");
        let usage = Usage {
            input_tokens: tokens,
            output_tokens: tokens / 5,
            cache_read_tokens: tokens * 8,
            ..Usage::default()
        };
        self.store()
            .set_run_usage(&run.id, &usage)
            .await
            .expect("it can be made");
        let error = (status != RunExitStatus::Success).then_some("The tests did not pass.");
        self.store()
            .finish_run(&run.id, status, error)
            .await
            .expect("it can be made");
    }

    async fn goes(&self, task: &Task, through: &[TaskStatus], reason: Option<&str>) {
        for status in through {
            let last = Some(status) == through.last();
            let said = reason.filter(|_| last);
            let set = self.store().set_task_status(&task.id, *status, said).await;
            set.expect("it can be made");
        }
    }
}

struct Wanted<'a> {
    title: &'a str,
    about: &'a str,
    files: &'a [&'a str],
    criteria: &'a [&'a str],
    after: &'a [&'a Task],
}

impl Trial {
    async fn task(&self, project: &Project, milestone: &str, wanted: Wanted<'_>) -> Task {
        let words = |all: &[&str]| all.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let new = NewTask {
            project_id: project.id.clone(),
            milestone_id: Some(milestone.into()),
            title: wanted.title.into(),
            description: wanted.about.into(),
            size: Some(lodestone_domain::TaskSize::Xs),
            scope_paths: words(wanted.files),
            context_files: words(wanted.files),
            acceptance_criteria: words(wanted.criteria),
            depends_on: wanted.after.iter().map(|t| t.id.clone()).collect(),
            token_estimate: 30_000,
            ..Default::default()
        };
        self.store()
            .create_task(&new)
            .await
            .expect("it can be made")
    }

    /// Two milestones: one that is done, and one with work that can really run.
    async fn plan(&self, project: &Project) {
        let milestone = |title: &str, goal: &str, order| NewMilestone {
            id: None,
            project_id: project.id.clone(),
            title: title.into(),
            goal: goal.into(),
            order,
            branch: None,
            in_folder: false,
            plan: None,
        };
        let store = self.store();
        let first = store
            .create_milestone(&milestone(
                "Right totals",
                "Every invoice adds up in cents.",
                0,
            ))
            .await;
        let second = store
            .create_milestone(&milestone(
                "Discounts and tax",
                "An invoice knows discounts and tax.",
                1,
            ))
            .await;
        let (first, second) = (
            first.expect("it can be made").id,
            second.expect("it can be made").id,
        );
        let files = &["invoice.py", "test_invoice.py"][..];
        let cents = self
            .task(
                project,
                &first,
                Wanted {
                    title: "Count in whole cents",
                    about: "`total` adds up whole cents.",
                    files,
                    criteria: &["Two lines of 250 cents give 500 cents."],
                    after: &[],
                },
            )
            .await;
        let line = self
            .task(
                project,
                &first,
                Wanted {
                    title: "Give a line as JSON",
                    about: "`line_json` gives a title and `amountMinor`.",
                    files,
                    criteria: &["A line has `title` and `amountMinor`."],
                    after: &[&cents],
                },
            )
            .await;
        use TaskStatus::{Done, InProgress, NeedsHuman, Ready, Verifying};
        for (n, task) in [&cents, &line].into_iter().enumerate() {
            if n == 1 {
                self.ran(task, RunKind::Execute, RunExitStatus::Failed, 9_000)
                    .await;
            }
            self.ran(task, RunKind::Execute, RunExitStatus::Success, 14_000)
                .await;
            self.goes(task, &[Ready, InProgress, Verifying, Done], None)
                .await;
            let said = store
                .set_task_result(&task.id, Some("Done, with tests."), None)
                .await;
            said.expect("it can be made");
        }
        let discount = self.task(project, &second, Wanted {
            title: "Add a discount to the total",
            about: "`total` takes an optional argument `discount` in whole percent. Fractions of a cent are rounded half up.",
            files,
            criteria: &[
                "Without a discount, the total is the same as before.",
                "A discount of 10 percent on 505 cents gives 455 cents.",
                "A discount below 0 or above 100 raises a ValueError.",
            ],
            after: &[&line],
        }).await;
        let tax = self.task(project, &second, Wanted {
            title: "Add tax after the discount",
            about: "`total` takes an optional argument `tax` in whole percent. It is added after the discount.",
            files,
            criteria: &["20 percent tax on 500 cents gives 600 cents."],
            after: &[&discount],
        }).await;
        let rates = self.task(project, &second, Wanted {
            title: "Add the customer rates of the sales team",
            about: "Put the rate of each customer into `RATES`, as the sales team decided. Never invent a rate.",
            files: &["rates.py"],
            criteria: &["`RATES` has every rate of the sales team."],
            after: &[&line],
        }).await;
        self.task(
            project,
            &second,
            Wanted {
                title: "Describe discounts and tax in the README",
                about: "A short section with one example for each.",
                files: &["README.md"],
                criteria: &["The README has an example with a discount and one with tax."],
                after: &[&tax, &rates],
            },
        )
        .await;
        self.ran(&rates, RunKind::Execute, RunExitStatus::Success, 6_000)
            .await;
        let why = "Claude Code cannot go on: the list of the sales team is missing.";
        self.goes(&rates, &[Ready, InProgress, NeedsHuman], Some(why))
            .await;
    }

    async fn library(&self) {
        let rule = |name: &str, paths: &[&str], text: &str| ItemDraft {
            name: name.into(),
            used_by: None,
            body: ItemBody::Rule {
                paths: paths.iter().map(|p| (*p).into()).collect(),
                priority: 50,
                text: text.into(),
            },
        };
        let skill = ItemDraft {
            name: "write-a-test".into(),
            used_by: None,
            body: ItemBody::Skill {
                description: "Use when a task needs a new test.".into(),
                tags: vec!["tests".into()],
                text: "Write the test first and see it fail. Then make it pass.".into(),
                files: vec![],
            },
        };
        for item in [
            rule("whole-cents", &[], "Amounts are whole cents, never floats."),
            rule(
                "python-style",
                &["**/*.py"],
                "Functions have a docstring of one line.",
            ),
            skill,
        ] {
            let made = self
                .store()
                .create_library_item(&self.workspace, item)
                .await;
            made.expect("it can be made");
        }
    }
}

#[tokio::test]
#[ignore = "makes data to try the real window with"]
async fn make_a_trial() {
    let folder = std::env::var_os("LODESTONE_TRIAL").expect("LODESTONE_TRIAL names a folder");
    let folder = PathBuf::from(folder);
    assert!(folder.is_absolute(), "LODESTONE_TRIAL is a whole path");
    assert!(!folder.exists(), "{} is there already", folder.display());
    let data = folder.join("data").join(APP);
    std::fs::create_dir_all(&data).expect("it can be made");
    let store = Store::open(&data.join(DB_FILE_NAME))
        .await
        .expect("it can be made");
    let app = mock_app();
    app.manage(AppState::new(store, data));
    let mut trial = Trial {
        app,
        projects: folder.join("projects"),
        workspace: String::new(),
    };
    let made = workspace::workspace_create(trial.state(), "Acme".into(), String::new()).await;
    trial.workspace = made.expect("it can be made").id;
    let billing = trial.project("billing-api", &BILLING).await;
    let shared = trial.project("shared-lib", &SHARED).await;
    let web = trial.project("web-app", &WEB).await;
    let note = "An amount is `amountMinor`, a whole number of cents.";
    trial
        .link(&billing, &web, LinkKind::Api, "GET /invoices", note)
        .await;
    trial
        .link(&shared, &web, LinkKind::Library, "@acme/money", "")
        .await;
    trial.plan(&billing).await;
    // As after an approved plan that was paused, so that it goes on with one click.
    let store = trial.store();
    let trusted = store.trust_project(&billing.id).await;
    trusted.expect("it can be made");
    for status in [ProjectStatus::Running, ProjectStatus::Paused] {
        let set = store.set_project_status(&billing.id, status, None).await;
        set.expect("it can be made");
    }
    trial.library().await;
    for (scope, id, tokens) in [
        (BudgetScope::Daily, None, 2_000_000),
        (BudgetScope::Project, Some(billing.id.as_str()), 1_000_000),
    ] {
        let set = trial.store().set_limit(scope, id, Some(tokens)).await;
        set.expect("it can be made");
    }
    trial.store().close().await;
}
