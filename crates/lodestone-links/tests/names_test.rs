//! Links that no file names by a package or a path: projects that know each other only by the name of a service.

mod common;

use common::{short, write, Projects};
use lodestone_domain::{Confidence, LinkKind};
use lodestone_links::{is_build_file, BranchFile};

const APP: (&str, &str) = (
    "invoices/src/main/resources/application.yml",
    "server:\n  port: 8080\nspring:\n  application:\n    name: billing-api\n  config:\n    import: \"optional:configserver:http://config:8888\"\n",
);

#[test]
fn a_config_repository_is_found_by_the_name_of_the_service() {
    let settings = ("billing-api.properties", "invoice.days=30\n");
    let links = Projects::new()
        .with("backend", &[APP])
        .with("settings", &[settings, ("application.properties", "a=1\n")])
        .links();
    assert_eq!(
        short(&links),
        [(
            "settings",
            "backend",
            LinkKind::SharedConfig,
            "Shared settings"
        )]
    );
    assert_eq!(
        links[0].why,
        "backend is \"billing-api\" in invoices/src/main/resources/application.yml:5, and settings has billing-api.properties for it."
    );
}

#[test]
fn the_place_that_says_how_a_project_runs_is_found_for_every_tool() {
    let app = [("package.json", "{\"name\": \"api\"}\n")];
    for (file, text) in [
        ("k8s/billing-api.yaml", "kind: Deployment\n"),
        ("charts/billing-api/values.yaml", "replicas: 2\n"),
        ("services/billing-api/fly.toml", "app = \"x\"\n"),
    ] {
        let links = Projects::new()
            .with("billing-api", &app)
            .with("infra", &[(file, text)])
            .links();
        let found = (
            "infra",
            "billing-api",
            LinkKind::SharedConfig,
            "Shared settings",
        );
        assert_eq!(short(&links), [found], "{file}");
        // Only the name speaks for it, so it is offered and not used.
        assert_eq!(links[0].confidence, Confidence::Medium);
    }
    // An everyday word is a folder in many projects.
    let links = Projects::new()
        .with("web", &app)
        .with("infra", &[("k8s/web/values.yaml", "replicas: 2\n")])
        .links();
    assert_eq!(short(&links), []);
}

#[test]
fn a_config_repository_needs_the_name_and_a_config_server() {
    let settings = ("billing-api.properties", "invoice.days=30\n");
    let no_server = "spring:\n  application:\n    name: billing-api\n";
    let deployed = "apiVersion: apps/v1\nkind: Deployment\n";
    for (what, app, file) in [
        ("no config server", no_server, settings),
        ("another name", APP.1, ("billing.properties", "a=1\n")),
        ("how it is deployed", APP.1, ("billing-api.yaml", deployed)),
    ] {
        let links = Projects::new()
            .with("backend", &[("src/main/resources/application.yml", app)])
            .with("settings", &[file])
            .links();
        assert_eq!(short(&links), [], "{what}");
    }
    // Two projects with one name: nobody can tell whose settings these are.
    let links = Projects::new()
        .with("backend", &[APP])
        .with("copy", &[APP])
        .with("settings", &[settings])
        .links();
    assert_eq!(short(&links), []);
}

#[test]
fn a_service_is_found_by_the_name_that_others_call() {
    let billing = (
        "src/main/resources/application.properties",
        "spring.application.name=billing-api\n",
    );
    let feign = "interface Billing {}\n@FeignClient(contextId = \"b\", name = \"billing-api\")\n";
    let calls = [
        ("a Feign client", "src/Billing.java", feign, 2),
        (
            "a gateway",
            "src/main/resources/application.yml",
            "routes:\n  - id: a\n    uri: lb://billing-api\n",
            3,
        ),
        (
            "an address inside",
            "deploy/env.properties",
            "billing.url=http://billing-api:8080\n",
            1,
        ),
    ];
    for (what, path, text, line) in calls {
        let links = Projects::new()
            .with("billing", &[billing])
            .with("shop", &[(path, text)])
            .links();
        assert_eq!(
            short(&links),
            [("billing", "shop", LinkKind::Api, "billing-api")],
            "{what}"
        );
        assert_eq!(
            links[0].why,
            format!("shop calls the service billing-api in {path}:{line}.")
        );
    }
    // Another service whose name only begins the same, one on the internet, and one's own.
    let others = "a=http://billing-api-old:80\nb=https://billing-api.example.com/x\n";
    let own = "a=http://billing-api:8080\n";
    let links = Projects::new()
        .with("billing", &[billing, ("own.properties", own)])
        .with("shop", &[("a.properties", others)])
        .links();
    assert_eq!(short(&links), []);
}

#[test]
fn a_service_is_also_named_by_the_compose_file_that_builds_it() {
    let compose = "services:\n  rates-api:\n    build: .\n  db:\n    image: postgres\n";
    let links = Projects::new()
        .with("rates", &[("compose.yaml", compose)])
        .with(
            "shop",
            &[(
                "src/a.ts",
                "get('http://rates-api:80/x')\nget('http://db:80/x')",
            )],
        )
        .links();
    assert_eq!(
        short(&links),
        [("rates", "shop", LinkKind::Api, "rates-api")]
    );
}

#[test]
fn a_call_in_the_settings_of_a_service_is_a_call_of_that_service() {
    let gateway = APP.1.replace("billing-api", "gateway-api");
    let shop = "spring.application.name=shop-api\n";
    let links = Projects::new()
        .with(
            "backend",
            &[("src/main/resources/application.yml", &gateway)],
        )
        .with(
            "shop",
            &[("src/main/resources/application.properties", shop)],
        )
        .with(
            "settings",
            &[
                ("gateway-api.properties", "\nroute.uri=http://shop-api:80\n"),
                // For every service, so nobody can tell who calls.
                ("application.properties", "x=http://gateway-api:80\n"),
            ],
        )
        .links();
    assert_eq!(
        short(&links),
        [
            (
                "settings",
                "backend",
                LinkKind::SharedConfig,
                "Shared settings"
            ),
            ("shop", "backend", LinkKind::Api, "shop-api"),
        ]
    );
    assert_eq!(
        links[1].why,
        "backend calls the service shop-api in gateway-api.properties:2 of settings."
    );
}

#[test]
fn a_maven_group_can_be_a_property() {
    let money = "<project><groupId>com.acme</groupId><artifactId>money</artifactId></project>";
    let web = "<project><groupId>org.web</groupId><artifactId>web</artifactId>\n<properties><acme.group>com.acme</acme.group></properties>\n<dependencyManagement><dependencies><dependency><groupId>${acme.group}</groupId>\n<artifactId>money</artifactId><type>pom</type><scope>import</scope></dependency></dependencies></dependencyManagement></project>";
    let links = Projects::new()
        .with("shared-lib", &[("pom.xml", money)])
        .with("web-app", &[("pom.xml", web)])
        .links();
    assert_eq!(
        short(&links),
        [("shared-lib", "web-app", LinkKind::Library, "com.acme:money")]
    );
    assert_eq!(links[0].why, "web-app uses com.acme:money in pom.xml:4.");
}

#[test]
fn a_package_that_only_another_branch_uses_is_found_and_less_sure() {
    let money = "<project><groupId>com.acme</groupId><artifactId>money</artifactId></project>";
    let before = "<project><groupId>com.acme</groupId><artifactId>web</artifactId></project>";
    let after = before.replace("</project>", "\n<dependencies><dependency><groupId>com.acme</groupId>\n<artifactId>money</artifactId></dependency></dependencies></project>");
    let mut projects = Projects::new()
        .with("shared-lib", &[("pom.xml", money)])
        .with("web-app", &[("pom.xml", before)]);
    assert_eq!(short(&projects.links()), []);
    projects.places[1].branches.push(BranchFile {
        branch: "origin/develop".into(),
        path: "pom.xml".into(),
        text: after.clone(),
    });
    let links = projects.links();
    assert_eq!(
        short(&links),
        [("shared-lib", "web-app", LinkKind::Library, "com.acme:money")]
    );
    assert_eq!(
        links[0].why,
        "web-app uses com.acme:money in pom.xml:3 on the branch origin/develop."
    );
    assert_eq!(links[0].confidence, Confidence::Medium);

    // What is in the folder says more.
    write(&projects.root("web-app").join("pom.xml"), &after);
    let links = projects.links();
    assert_eq!(links[0].why, "web-app uses com.acme:money in pom.xml:3.");
    assert_eq!(links[0].confidence, Confidence::High);
}

#[test]
fn only_build_files_that_people_wrote_count_on_other_branches() {
    for path in ["pom.xml", "billing/pom.xml", "gradle/libs.versions.toml"] {
        assert!(is_build_file(path), "{path}");
    }
    for path in ["src/a.ts", "node_modules/x/package.json", ".cache/pom.xml"] {
        assert!(!is_build_file(path), "{path}");
    }
}

#[test]
fn a_library_that_comes_as_a_whole_is_one_suggestion() {
    let names = ["http", "logging", "money", "storage", "utils"];
    let module = |name: &str| {
        format!("<project><groupId>com.acme</groupId><artifactId>{name}</artifactId></project>")
    };
    let modules = names.map(|name| (format!("{name}/pom.xml"), module(name)));
    let modules: Vec<_> = modules
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let uses = |names: &[&str]| {
        let one = |n: &&str| {
            format!("<dependency><groupId>com.acme</groupId><artifactId>{n}</artifactId></dependency>\n")
        };
        let all: String = names.iter().map(one).collect();
        format!("<project><groupId>com.acme</groupId><artifactId>web</artifactId>\n<dependencies>{all}</dependencies></project>")
    };
    let links = |names: &[&str]| {
        Projects::new()
            .with("shared-lib", &modules)
            .with("web-app", &[("pom.xml", &uses(names))])
            .links()
    };
    let one_by_one = links(&names[..3]);
    assert_eq!(one_by_one.len(), 3);
    let together = links(&names);
    assert_eq!(
        short(&together),
        [(
            "shared-lib",
            "web-app",
            LinkKind::Library,
            "5 packages of shared-lib"
        )]
    );
    assert_eq!(
        together[0].why,
        "web-app uses com.acme:http in pom.xml:2. It uses 4 more packages of shared-lib."
    );
}
