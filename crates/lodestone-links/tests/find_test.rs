//! Projects on disk, and the links that are found between them.

use std::fs;
use std::path::{Path, PathBuf};

use lodestone_domain::LinkKind;
use lodestone_links::{find, FoundDraft, Place};

struct Projects {
    dir: tempfile::TempDir,
    places: Vec<Place>,
}

impl Projects {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("the test can be set up"),
            places: vec![],
        }
    }

    /// A project with these files. Its id is its name.
    fn with(mut self, name: &str, files: &[(&str, &str)]) -> Self {
        let root = self.dir.path().join(name);
        fs::create_dir_all(&root).expect("the test can be set up");
        for (path, text) in files {
            write(&root.join(path), text);
        }
        self.places.push(Place {
            id: name.into(),
            name: name
                .rsplit('/')
                .next()
                .expect("the test can be set up")
                .into(),
            root,
        });
        self
    }

    fn links(&self) -> Vec<FoundDraft> {
        let found = find(&self.places);
        assert_eq!(found.notes, Vec::<String>::new());
        found.links
    }

    fn root(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("the test can be set up"))
        .expect("the test can be set up");
    fs::write(path, text).expect("the test can be set up");
}

/// From, to, kind and title.
fn short(links: &[FoundDraft]) -> Vec<(&str, &str, LinkKind, &str)> {
    let short = |l| {
        let l: &FoundDraft = l;
        (&*l.from_id, &*l.to_id, l.kind, &*l.title)
    };
    links.iter().map(short).collect()
}

#[test]
fn a_package_of_one_project_that_another_one_uses_is_a_library() {
    let used = [
        ("npm", "package.json", r#"{"name": "@acme/money"}"#, "package.json", r#"{"name": "web", "dependencies": {"@acme/money": "^2", "react": "^19"}}"#, "@acme/money"),
        ("npm under another name", "packages/money/package.json", r#"{"name": "@acme/money"}"#, "app/package.json", r#"{"devDependencies": {"cash": "npm:@acme/money@^2"}}"#, "@acme/money"),
        ("cargo", "Cargo.toml", "[package]\nname = \"acme-money\"", "Cargo.toml", "[target.'cfg(unix)'.dependencies]\ncash = { version = \"1\", package = \"acme-money\" }", "acme-money"),
        ("a cargo workspace", "Cargo.toml", "[package]\nname = \"acme-money\"", "Cargo.toml", "[workspace.dependencies]\nacme-money = \"1\"", "acme-money"),
        ("python", "pyproject.toml", "[project]\nname = \"Acme.Money\"", "pyproject.toml", "[project]\nname = \"web\"\ndependencies = [\"acme_money[fast]>=2; python_version>'3'\"]", "acme-money"),
        ("poetry", "pyproject.toml", "[tool.poetry]\nname = \"acme-money\"", "pyproject.toml", "[tool.poetry.group.dev.dependencies]\nacme-money = \"^1\"", "acme-money"),
        ("requirements", "pyproject.toml", "[project]\nname = \"acme-money\"", "requirements-dev.txt", "# ours\n-r base.txt\nacme-money==2.0 # pinned\n", "acme-money"),
        ("go", "go.mod", "module acme.example/money\n\ngo 1.24\n", "go.mod", "module acme.example/web\nrequire (\n\tacme.example/money v1.2.0 // indirect\n)\n", "acme.example/money"),
        ("go on one line", "go.mod", "module acme.example/money", "go.mod", "module acme.example/web\nrequire acme.example/money v1.2.0", "acme.example/money"),
        (
            "maven", "money/pom.xml", "<project><parent><groupId>com.acme</groupId><artifactId>all</artifactId></parent><artifactId>money</artifactId></project>",
            "pom.xml", "<project><groupId>com.acme</groupId><artifactId>web</artifactId><dependencies><dependency><groupId>com.acme</groupId><artifactId>money</artifactId><version>1</version></dependency></dependencies></project>",
            "com.acme:money",
        ),
    ];
    for (what, gives_path, gives, uses_path, uses, title) in used {
        let projects = Projects::new()
            .with("shared-lib", &[(gives_path, gives)])
            .with("web-app", &[(uses_path, uses)]);
        let links = projects.links();
        assert_eq!(
            short(&links),
            [("shared-lib", "web-app", LinkKind::Library, title)],
            "{what}"
        );
        assert_eq!(
            links[0].why,
            format!("web-app uses {title} in {uses_path}.")
        );
    }
}

#[test]
fn a_gradle_package_is_known_by_its_group_and_its_name() {
    let settings = ("settings.gradle.kts", "rootProject.name = \"money\"");
    let used = [
        (
            "build.gradle.kts",
            "dependencies {\n  implementation(\"com.acme:money:1.2\")\n}",
        ),
        (
            "gradle/libs.versions.toml",
            "[libraries]\nmoney = { module = \"com.acme:money\", version = \"1\" }",
        ),
    ];
    let groups = [
        ("gradle.properties", "version=1\ngroup=com.acme\n"),
        ("build.gradle.kts", "group = \"com.acme\""),
    ];
    for (used, group) in used.into_iter().flat_map(|u| groups.map(|g| (u, g))) {
        let links = Projects::new()
            .with("shared-lib", &[settings, group])
            .with("web-app", &[used])
            .links();
        let title = "com.acme:money";
        assert_eq!(
            short(&links),
            [("shared-lib", "web-app", LinkKind::Library, title)]
        );
        // Nobody can tell which "money" it is when the project does not say its group.
        let links = Projects::new()
            .with("shared-lib", &[settings])
            .with("web-app", &[used])
            .links();
        assert_eq!(short(&links), []);
    }
}

#[test]
fn a_package_of_the_own_maven_group_is_known() {
    let money = "<project><groupId>com.acme</groupId><artifactId>money</artifactId></project>";
    let web = "<project><groupId>GROUP</groupId><artifactId>web</artifactId><dependencies><dependency><groupId>${project.groupId}</groupId><artifactId>money</artifactId></dependency></dependencies></project>";
    for (group, count) in [("com.acme", 1), ("org.other", 0)] {
        let web = web.replace("GROUP", group);
        let links = Projects::new()
            .with("shared-lib", &[("pom.xml", money)])
            .with("web-app", &[("pom.xml", &web)])
            .links();
        assert_eq!(links.len(), count, "{group}");
    }
}

#[test]
fn gradle_groups_that_differ_are_no_link() {
    let links = Projects::new()
        .with(
            "shared-lib",
            &[
                ("settings.gradle", "rootProject.name = 'money'"),
                ("build.gradle", "group = 'com.acme'"),
            ],
        )
        .with(
            "web-app",
            &[("build.gradle", "implementation 'org.other:money:1'")],
        )
        .links();
    assert_eq!(short(&links), []);
}

#[test]
fn a_name_that_two_projects_give_says_nothing() {
    let web = r#"{"name": "web", "dependencies": {"web": "1", "app": "1"}}"#;
    let links = Projects::new()
        .with("one", &[("package.json", r#"{"name": "app"}"#)])
        .with("two", &[("package.json", r#"{"name": "app"}"#)])
        // Its own package is no link either.
        .with("three", &[("package.json", web)])
        .links();
    assert_eq!(short(&links), []);
}

const SPEC: &str = r#"openapi: 3.1.0
# The invoices.
info:
  title: "Invoices REST"
  description: |
    paths:
      /wrong/path:
  version: 2.0.0
servers:
  - url: https://billing.acme.example/v2
paths:
  /invoices:
    get: {}
  '/invoices/{id}':
    get: {}
  /invoices/{id}/lines:
    get: {}
"#;

#[test]
fn an_api_is_found_by_the_paths_that_are_called() {
    let calls =
        "const all = get('/v2/invoices?page=1');\nconst lines = get(`/v2/invoices/${id}/lines`);\n";
    let projects = Projects::new()
        .with("billing-api", &[("docs/openapi.yaml", SPEC)])
        .with("web-app", &[("src/api.ts", calls)]);
    let links = projects.links();
    assert_eq!(
        short(&links),
        [("billing-api", "web-app", LinkKind::Api, "Invoices REST")]
    );
    assert_eq!(
        links[0].why,
        "web-app calls /invoices and /invoices/{id}/lines in src/api.ts."
    );

    // One path alone can be anything, and so can paths that the project serves itself.
    let one = Projects::new()
        .with("billing-api", &[("openapi.yaml", SPEC)])
        .with("web-app", &[("src/api.ts", "get('/invoices')")]);
    assert_eq!(short(&one.links()), []);
    // Who serves some paths and calls others is found by those that it calls, and also by a local address.
    let gateway = "app.get('/invoices', all);\nfetch(`http://billing:8080/v2/invoices/${id}`);\nfetch(`${BASE}/invoices/${id}/lines`);";
    let gateway = Projects::new()
        .with("billing-api", &[("openapi.yaml", SPEC)])
        .with("web-app", &[("src/a.ts", gateway)]);
    assert_eq!(
        gateway.links()[0].why,
        "web-app calls /invoices/{id} and /invoices/{id}/lines in src/a.ts."
    );
    // The address of the API itself is no stranger.
    let calls = calls.replace("/v2", "https://billing.acme.example/v2");
    let known = Projects::new()
        .with("billing-api", &[("openapi.yaml", SPEC)])
        .with("web-app", &[("src/a.ts", &calls)]);
    assert_eq!(known.links().len(), 1);
    // The words of a server can also be those of a client.
    let feign = "@FeignClient(name = \"billing\")\ninterface Billing {\n  @GetMapping(\"/invoices\") all();\n  @GetMapping(\"/invoices/{id}\") one();\n}";
    let client = Projects::new()
        .with("billing-api", &[("openapi.yaml", SPEC)])
        .with("web-app", &[("src/Billing.java", feign)]);
    assert_eq!(client.links().len(), 1);
    let own = Projects::new()
        .with("billing-api", &[("openapi.yaml", SPEC)])
        .with("copy", &[("openapi.yaml", SPEC), ("src/api.ts", &calls)]);
    assert_eq!(short(&own.links()), []);
}

#[test]
fn an_api_is_found_by_its_address_and_by_its_file() {
    let json = r#"{"swagger": "2.0", "info": {"title": "Rates"}, "host": "rates.acme.example", "paths": {"/rates": {}}}"#;
    let by_host = Projects::new()
        .with("rates", &[("api/swagger.json", json)])
        .with(
            "web-app",
            &[("src/config.py", "BASE = 'https://rates.acme.example/v1'")],
        );
    let links = by_host.links();
    assert_eq!(
        short(&links),
        [("rates", "web-app", LinkKind::Api, "Rates")]
    );
    assert_eq!(
        links[0].why,
        "web-app uses the address rates.acme.example in src/config.py."
    );

    let scripts = r#"{"scripts": {"types": "openapi-typescript ../billing-api/openapi.yaml -o src/api.d.ts"}}"#;
    let by_file = Projects::new()
        .with("billing-api", &[("openapi.yaml", SPEC)])
        .with("web-app", &[("package.json", scripts)]);
    let links = by_file.links();
    assert_eq!(
        short(&links),
        [("billing-api", "web-app", LinkKind::Api, "Invoices REST")]
    );
    assert_eq!(
        links[0].why,
        "web-app reads openapi.yaml of billing-api in package.json."
    );
}

#[test]
fn events_need_one_who_sends_and_one_who_listens() {
    let sends = "bus.publish(\"invoice.paid\", x); kafka.send(\"invoice.voided\", x); log.send(\"never.heard\", x);";
    let listens = "@KafkaListener(topics = \"invoice.paid\")\nfun a() {}\nbus.on('invoice.voided') { }\nbus.on(\"cart.closed\") {}";
    let links = Projects::new()
        .with("billing-api", &[("src/Events.java", sends)])
        .with("mobile", &[("app/Events.kt", listens)])
        .with("web-app", &[("src/a.ts", "publish('invoice.paid')")])
        .links();
    let title = "invoice.paid, invoice.voided";
    let expected = [
        ("billing-api", "mobile", LinkKind::Events, title),
        ("web-app", "mobile", LinkKind::Events, "invoice.paid"),
    ];
    assert_eq!(short(&links), expected);
    assert_eq!(
        links[0].why,
        "billing-api sends invoice.paid and invoice.voided in src/Events.java, and mobile listens in app/Events.kt."
    );
    // A new event between the two is the same link.
    assert_eq!(links[0].key, "");
}

#[test]
fn events_are_found_in_their_specs() {
    // In version 2 an operation says what the others do, in version 3 what the project does.
    let two = "asyncapi: 2.6.0\ninfo:\n  title: Billing events\nchannels:\n  invoice/paid:\n    subscribe:\n      operationId: x\n";
    let three = "asyncapi: 3.0.0\nchannels:\n  paid:\n    address: invoice/paid\noperations:\n  onPaid:\n    action: receive\n    channel:\n      $ref: '#/channels/paid'\n";
    let links = Projects::new()
        .with("billing-api", &[("asyncapi.yaml", two)])
        .with("mobile", &[("asyncapi.yml", three)])
        .links();
    assert_eq!(
        short(&links),
        [("billing-api", "mobile", LinkKind::Events, "invoice/paid")]
    );
}

#[test]
fn a_file_of_another_project_is_code_or_configuration() {
    let links = Projects::new()
        .with("infra", &[("config/queues.yaml", "a: 1"), ("config/.env", "A=1"), ("README.md", "")])
        .with("shared-lib", &[("src/money.ts", "export {}"), ("src/index.ts", "")])
        .with("billing-api", &[(
            "deploy/compose.yaml",
            "env_file: ../../infra/config/.env\nfile: ../../infra/config/queues.yaml\nx: ../../infra/README.md\ny: ../../infra/gone.yaml\n",
        )])
        .with("web-app", &[("src/a/total.ts", "import { sum } from '../../../shared-lib/src/money';\nimport x from '../b';")])
        .links();
    let expected = [
        (
            "infra",
            "billing-api",
            LinkKind::SharedConfig,
            "config/.env",
        ),
        (
            "infra",
            "billing-api",
            LinkKind::SharedConfig,
            "config/queues.yaml",
        ),
        ("shared-lib", "web-app", LinkKind::Library, "shared-lib"),
    ];
    assert_eq!(short(&links), expected);
    assert_eq!(
        links[0].why,
        "billing-api reads config/.env of infra in deploy/compose.yaml."
    );
    assert_eq!(
        links[2].why,
        "web-app imports src/money.ts of shared-lib in src/a/total.ts."
    );
}

#[test]
fn tests_and_what_programs_made_are_not_read() {
    let sends = "publish('invoice.paid')";
    let links = Projects::new()
        .with("mobile", &[("src/a.ts", "subscribe('invoice.paid')")])
        .with(
            "web-app",
            &[
                ("node_modules/x/index.js", sends),
                ("src/a.test.ts", sends),
                ("tests/a.ts", sends),
                (".cache/a.ts", sends),
                (
                    "vendor/x/package.json",
                    r#"{"dependencies": {"mobile": "1"}}"#,
                ),
            ],
        )
        .links();
    assert_eq!(short(&links), []);
}

#[test]
fn a_project_inside_another_one_is_only_itself() {
    let links = Projects::new()
        .with("all", &[("package.json", r#"{"name": "all"}"#)])
        .with(
            "all/packages/money",
            &[("package.json", r#"{"name": "@acme/money"}"#)],
        )
        .with(
            "web-app",
            &[("package.json", r#"{"dependencies": {"@acme/money": "1"}}"#)],
        )
        .links();
    assert_eq!(
        short(&links),
        [(
            "all/packages/money",
            "web-app",
            LinkKind::Library,
            "@acme/money"
        )]
    );
}

#[cfg(unix)]
#[test]
fn links_on_disk_are_not_followed() {
    let projects = Projects::new()
        .with("shared-lib", &[("package.json", r#"{"name": "money"}"#)])
        .with("web-app", &[])
        .with(
            "other",
            &[("package.json", r#"{"dependencies": {"money": "1"}}"#)],
        );
    let other = projects.root("other");
    std::os::unix::fs::symlink(&other, projects.root("web-app").join("linked")).unwrap();
    std::os::unix::fs::symlink(
        other.join("package.json"),
        projects.root("web-app").join("package.json"),
    )
    .unwrap();
    assert_eq!(
        short(&projects.links()),
        [("shared-lib", "other", LinkKind::Library, "money")]
    );
}

#[test]
fn what_cannot_be_read_is_named_and_the_rest_goes_on() {
    let mut projects = Projects::new()
        .with("shared-lib", &[("package.json", r#"{"name": "money"}"#)])
        .with(
            "web-app",
            &[
                ("package.json", r#"{"dependencies": {"money": "1"}}"#),
                ("a/package.json", "{broken"),
            ],
        )
        .with("gone", &[]);
    projects.places[2].root = projects.root("not-there");
    write(
        &projects.root("web-app").join("src/big.ts"),
        &"x".repeat(2_000_000),
    );
    let found = find(&projects.places);
    assert_eq!(
        short(&found.links),
        [("shared-lib", "web-app", LinkKind::Library, "money")]
    );
    assert_eq!(found.unread, ["gone"]);
    assert_eq!(found.notes.len(), 3, "{:?}", found.notes);
    assert!(found
        .notes
        .iter()
        .any(|n| n.contains("a/package.json of web-app")));
    assert!(found
        .notes
        .iter()
        .any(|n| n.contains("src/big.ts of web-app")));
    assert!(found.notes.iter().any(|n| n.contains("folder of gone")));
}

#[test]
fn names_of_strangers_stay_one_plain_line() {
    let title = format!("openapi: 3.0.0\ninfo:\n  title: \"Rates\u{202e}\u{7} {}\"\nservers:\n  - url: https://rates.acme.example\n", "x".repeat(300));
    let links = Projects::new()
        .with("rates", &[("openapi.yaml", &title)])
        .with(
            "web-app",
            &[("a.ts", "get('https://rates.acme.example/x')")],
        )
        .links();
    assert!(
        links[0].title.starts_with("Rates xxx"),
        "{}",
        links[0].title
    );
    assert_eq!(links[0].title.chars().count(), 120);
}

#[test]
fn a_folder_that_is_too_deep_does_not_end_the_rest() {
    let deep = format!("{}package.json", "a/".repeat(30));
    let projects = Projects::new()
        .with("shared-lib", &[("package.json", r#"{"name": "money"}"#)])
        .with(
            "web-app",
            &[
                (&deep, "{}"),
                ("b/package.json", r#"{"dependencies": {"money": "1"}}"#),
            ],
        );
    let found = find(&projects.places);
    assert_eq!(
        short(&found.links),
        [("shared-lib", "web-app", LinkKind::Library, "money")]
    );
    assert_eq!(
        found.notes,
        ["web-app is very large. Only a part of it was read."]
    );
}

#[test]
fn hostile_files_end_soon() {
    let deep = "[".repeat(200_000);
    let steps: String = (0..3_000)
        .map(|n| format!("{}a:\n", " ".repeat(n % 1_500)))
        .collect();
    let spec = format!("openapi: 3.0.0\n{steps}");
    let source = "publish(".repeat(100_000);
    let started = std::time::Instant::now();
    let projects = Projects::new()
        .with(
            "one",
            &[
                ("package.json", &deep),
                ("openapi.yaml", &spec),
                ("a.ts", &source),
            ],
        )
        .with(
            "two",
            &[
                ("pom.xml", &"<a>".repeat(100_000)),
                ("b.ts", &"../".repeat(200_000)),
            ],
        );
    find(&projects.places);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
