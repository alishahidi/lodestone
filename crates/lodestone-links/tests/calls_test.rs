//! What stands behind a link: every use with its line, and whether it fits.

mod common;

use common::{write, Projects};
use lodestone_domain::walk::FitState;
use lodestone_domain::{LinkCall, LinkKind};
use lodestone_links::{look, Between};

/// The uses behind a link from the first project to the second one.
fn behind(projects: &Projects, kind: LinkKind, known: &[LinkCall]) -> Vec<LinkCall> {
    let link = Between {
        link_id: "link".into(),
        from_id: projects.places[0].id.clone(),
        to_id: projects.places[1].id.clone(),
        kind,
        known: known.to_vec(),
    };
    let mut found = look(&projects.places, &[link]);
    found.calls.remove(0).1
}

fn short(calls: &[LinkCall]) -> Vec<(&str, FitState, &str)> {
    let all = calls.iter();
    all.map(|c| (c.name.as_str(), c.state, c.place.as_str()))
        .collect()
}

#[test]
fn a_package_an_event_and_a_file_are_there_until_they_go() {
    let projects = Projects::new()
        .with(
            "shared-lib",
            &[
                ("package.json", r#"{"name": "@acme/money"}"#),
                ("src/round.ts", "export const round = 1"),
                ("send.ts", "publish('invoice.paid', x)"),
            ],
        )
        .with(
            "web-app",
            &[
                (
                    "package.json",
                    r#"{"dependencies": {"@acme/money": "1", "react": "19"}}"#,
                ),
                ("a.ts", "import x from '../shared-lib/src/round'"),
                (
                    "b.ts",
                    "subscribe('invoice.paid', x)\nsubscribe('invoice.late', y)\nsubscribe('user.new', z)",
                ),
            ],
        );
    let root = projects.root("shared-lib");
    let library = behind(&projects, LinkKind::Library, &[]);
    assert_eq!(
        short(&library),
        [
            ("@acme/money", FitState::Has, "package.json:1"),
            ("src/round", FitState::Has, "a.ts:1")
        ]
    );
    // An event that it was never seen to send is not sure, and one of somebody else is no matter here.
    let events = behind(&projects, LinkKind::Events, &[]);
    assert_eq!(
        short(&events),
        [
            ("invoice.late", FitState::Unclear, "b.ts:2"),
            ("invoice.paid", FitState::Has, "b.ts:1")
        ]
    );
    write(&root.join("package.json"), r#"{"name": "@acme/cash"}"#);
    write(&root.join("send.ts"), "publish('invoice.sent', x)");
    std::fs::remove_file(root.join("src/round.ts")).expect("the test can be set up");
    let library = behind(&projects, LinkKind::Library, &library);
    let states: Vec<_> = library.iter().map(|c| c.state).collect();
    assert_eq!(states, [FitState::Missing, FitState::Missing]);
    let events = behind(&projects, LinkKind::Events, &events);
    assert_eq!(
        short(&events)[0],
        ("invoice.paid", FitState::Missing, "b.ts:1")
    );
}

#[test]
fn a_setting_is_looked_up_for_every_place_and_its_value_stays_where_it_is() {
    let secret = "PRETEND-SECRET-1234";
    let kept = format!("rate:\n  url: {secret}\n");
    let projects = Projects::new()
        .with("billing-config", &[("billing-api-staging.yml", &kept)])
        .with(
            "billing-api",
            &[(
                "main.py",
                "a = os.environ[\"RATE_URL\"]\nb = os.environ[\"TAX_URL\"]\n",
            )],
        );
    let calls = behind(&projects, LinkKind::SharedConfig, &[]);
    assert_eq!(
        short(&calls),
        [
            ("TAX_URL", FitState::Unclear, "main.py:2"),
            ("RATE_URL", FitState::Has, "main.py:1")
        ]
    );
    assert_eq!(calls[1].there.as_deref(), Some("billing-api-staging.yml:2"));
    assert!(!format!("{calls:?}").contains(secret));
    let file = projects
        .root("billing-config")
        .join("billing-api-staging.yml");
    write(&file, "tax:\n  other: 1\n");
    let calls = behind(&projects, LinkKind::SharedConfig, &calls);
    assert_eq!(
        short(&calls)[0],
        ("RATE_URL", FitState::Missing, "main.py:1")
    );
}

#[test]
fn what_could_not_be_read_is_not_gone() {
    let projects = Projects::new()
        .with(
            "shared-lib",
            &[("package.json", r#"{"name": "@acme/money"}"#)],
        )
        .with(
            "web-app",
            &[("package.json", r#"{"dependencies": {"@acme/money": "1"}}"#)],
        );
    let seen = behind(&projects, LinkKind::Library, &[]);
    // In the middle of a merge.
    let file = projects.root("shared-lib").join("package.json");
    write(&file, "<<<<<<< HEAD\n{");
    let broken = behind(&projects, LinkKind::Library, &seen);
    assert_eq!(broken[0].state, FitState::Unclear, "{broken:?}");
    // It is remembered through that, so that it can be said when it is really gone.
    write(&file, r#"{"name": "@acme/cash"}"#);
    let gone = behind(&projects, LinkKind::Library, &broken);
    assert_eq!(gone[0].state, FitState::Missing);
}

#[test]
fn a_route_of_a_gateway_is_never_missing_and_a_whole_file_of_settings_is() {
    let projects = Projects::new()
        .with(
            "gateway",
            &[("routes.yml", "predicates:\n  - Path=/rates/**\n")],
        )
        .with(
            "billing-api",
            &[(
                "main.py",
                "@app.get(\"/rates/today\")\ndef a(): pass\nb = os.environ[\"RATE_URL\"]\n",
            )],
        );
    let seen = behind(&projects, LinkKind::SharedConfig, &[]);
    let file = projects.root("gateway").join("routes.yml");
    write(&file, "predicates:\n  - Path=/api/**\n");
    let calls = behind(&projects, LinkKind::SharedConfig, &seen);
    assert!(
        calls.iter().all(|c| c.state != FitState::Missing),
        "{calls:?}"
    );

    let kept = projects.root("gateway").join("billing-api.yml");
    std::fs::remove_file(&file).expect("the test can be set up");
    write(&kept, "rate:\n  url: here\n");
    let seen = behind(&projects, LinkKind::SharedConfig, &[]);
    assert_eq!(short(&seen)[0].1, FitState::Has, "{seen:?}");
    std::fs::remove_file(&kept).expect("the test can be set up");
    let calls = behind(&projects, LinkKind::SharedConfig, &seen);
    assert_eq!(
        short(&calls)[0],
        ("RATE_URL", FitState::Missing, "main.py:3")
    );
}

#[test]
fn a_route_that_another_project_answers_is_not_called_broken() {
    let route = "app.get('/users/:id', show)";
    let projects = Projects::new()
        .with("billing-api", &[("a.js", route)])
        .with("web-app", &[("b.ts", "fetch('/users/7')")])
        .with("users-api", &[("c.js", route)]);
    let seen = behind(&projects, LinkKind::Api, &[]);
    assert_eq!(seen[0].state, FitState::Has, "{seen:?}");
    write(
        &projects.root("billing-api").join("a.js"),
        "app.get('/bills', all)",
    );
    let calls = behind(&projects, LinkKind::Api, &seen);
    assert_eq!(calls[0].state, FitState::Unclear, "{calls:?}");
}
