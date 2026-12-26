//! Suggestions that are wrong, and obvious ones that are missed.

use std::fs;

use lodestone_links::{find, FoundDraft, Place};

/// What is found between projects with these files.
fn found(projects: &[(&str, &[(&str, &str)])]) -> Vec<FoundDraft> {
    let dir = tempfile::tempdir().expect("the test can be set up");
    let mut places = vec![];
    for (name, files) in projects {
        let root = dir.path().join(name);
        fs::create_dir_all(&root).expect("the test can be set up");
        for (path, text) in *files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().expect("the test can be set up"))
                .expect("the test can be set up");
            fs::write(path, text).expect("the test can be set up");
        }
        places.push(Place {
            id: (*name).into(),
            name: (*name).into(),
            root,
            branches: vec![],
        });
    }
    find(&places).links
}

fn reasons(links: &[FoundDraft]) -> Vec<&str> {
    links.iter().map(|l| l.why.as_str()).collect()
}

const NONE: [&str; 0] = [];

const INVOICES: &str = "openapi: 3.0.0\ninfo:\n  title: Invoices REST\nservers:\n  - url: https://billing.acme.example/v1\npaths:\n  /customers:\n    get: {}\n  /invoices/{id}:\n    get: {}\n  /health:\n    get: {}\n  /metrics:\n    get: {}\n";

#[test]
fn paths_that_are_called_at_the_address_of_a_stranger_are_no_link() {
    let shop = "await fetch('https://api.payments.example/v1/customers');\nawait fetch(`https://api.payments.example/v1/invoices/${id}`);\n";
    let links = found(&[
        ("billing-api", &[("openapi.yaml", INVOICES)]),
        ("shop", &[("src/pay.ts", shop)]),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn paths_that_a_project_serves_itself_are_no_call() {
    let serves = "app.get('/health', (q, r) => r.sendStatus(200));\napp.get('/metrics', (q, r) => r.end(all()));\n";
    let links = found(&[
        ("billing-api", &[("openapi.yaml", INVOICES)]),
        ("mail-worker", &[("src/server.ts", serves)]),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn the_api_of_a_stranger_that_two_projects_use_is_no_link() {
    let spec = "openapi: 3.0.0\ninfo:\n  title: Payments\nservers:\n  - url: https://api.payments.example\npaths:\n  /charges:\n    post: {}\n";
    let links = found(&[
        (
            "billing-api",
            &[
                ("third-party/payments.yaml", spec),
                ("src/pay.ts", "const BASE = 'https://api.payments.example';"),
            ],
        ),
        (
            "shop",
            &[("src/pay.ts", "const BASE = 'https://api.payments.example';")],
        ),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn a_package_of_another_group_is_no_link() {
    let links = found(&[
        (
            "billing-api",
            &[
                ("settings.gradle", "rootProject.name = 'core'"),
                ("gradle.properties", "group=com.acme\n"),
            ],
        ),
        (
            "mobile",
            &[(
                "build.gradle",
                "dependencies {\n  implementation 'com.google.zxing:core:3.5.3'\n}",
            )],
        ),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn a_dependency_that_is_commented_out_is_no_link() {
    let links = found(&[
        (
            "shared-lib",
            &[
                ("settings.gradle", "rootProject.name = 'money'"),
                ("build.gradle", "group = 'com.acme'"),
            ],
        ),
        (
            "mobile",
            &[(
                "build.gradle",
                "dependencies {\n  // implementation 'com.acme:money:1.2'\n}",
            )],
        ),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn a_path_in_a_comment_is_no_import() {
    let links = found(&[
        ("billing-api", &[("src/money.ts", "export {}")]),
        (
            "web-app",
            &[(
                "src/money.ts",
                "// Was copied from ../../billing-api/src/money.ts, and is our own now.\nexport {}",
            )],
        ),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn an_event_in_a_comment_is_no_link() {
    let links = found(&[
        (
            "billing-api",
            &[("src/a.ts", "// We no longer publish('invoice.paid')\n")],
        ),
        ("mobile", &[("src/a.ts", "bus.on('invoice.paid', f)")]),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn a_python_file_named_requirements_is_no_manifest() {
    let links = found(&[
        (
            "shared-lib",
            &[("pyproject.toml", "[project]\nname = \"money\"")],
        ),
        ("web-app", &[("src/requirements.py", "money = 3\n")]),
    ]);
    assert_eq!(reasons(&links), NONE);
}

#[test]
fn a_shared_parent_pom_is_a_link() {
    let links = found(&[
        ("build-parent", &[("pom.xml", "<project><groupId>com.acme</groupId><artifactId>acme-parent</artifactId></project>")]),
        ("billing-api", &[("pom.xml", "<project><parent><groupId>com.acme</groupId><artifactId>acme-parent</artifactId><version>1</version></parent><artifactId>billing</artifactId></project>")]),
    ]);
    assert_eq!(links.len(), 1);
}

#[test]
fn a_folder_of_python_requirements_is_read() {
    let links = found(&[
        (
            "shared-lib",
            &[("pyproject.toml", "[project]\nname = \"acme-money\"")],
        ),
        ("web-app", &[("requirements/base.txt", "acme-money==1\n")]),
    ]);
    assert_eq!(links.len(), 1);
}

#[test]
fn a_large_api_and_many_calls_end_soon() {
    let paths: String = (0..10_000).map(|n| format!("  /a/{{x}}/b{n}:\n")).collect();
    let spec = format!("openapi: 3.0.0\npaths:\n{paths}");
    let calls: String = (0..20_000)
        .map(|n| format!("get('/a/1/c{n}');\n"))
        .collect();
    let started = std::time::Instant::now();
    found(&[
        ("one", &[("openapi.yaml", &spec)]),
        ("two", &[("a.ts", &calls)]),
    ]);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
