// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The dependency rule between Tomori's core crates, its environments' crates and its apps, as `design/environments.md` requires: an environment's common and server crates build no renderer or GPU stack, its common and client crates build no server crate, and no core crate depends on an environment's crate or on an app, in any kind of dependency, development dependencies included, or builds an environment's crate with every feature but its `app`, so that environments register themselves with the apps rather than the core knowing them; and, as `design/projection.md` requires, no client builds the server's code highlighting, nor, as `design/data-sources.md` requires, a data source.
use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// The workspace's manifest.
fn manifest() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml"))
}

/// `cargo` with `arguments`, for the workspace, and what it prints.
fn cargo(arguments: &[&str]) -> String {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(arguments)
        .arg("--manifest-path")
        .arg(manifest())
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "cargo {arguments:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("cargo prints UTF-8")
}

/// The workspace's packages, as `cargo metadata` describes them, without their dependencies' own.
fn packages() -> Vec<Value> {
    let metadata: Value = serde_json::from_str(&cargo(&[
        "metadata",
        "--locked",
        "--format-version",
        "1",
        "--no-deps",
    ]))
    .expect("cargo metadata prints JSON");
    metadata["packages"]
        .as_array()
        .expect("cargo metadata lists packages")
        .clone()
}

/// What a workspace package is, by its name.
#[derive(Debug, PartialEq, Eq)]
enum Role {
    /// An environment's crate: `tomori-environment-NAME`, its common crate, or `…-server` or `…-client`, its halves. `tomori-environment`, the interface of a server side, is core.
    Environment(Half),
    /// One of Tomori's own programs, which registers Tomori's own environments: `tomori-server-application`.
    App,
    /// An example of a downstream project, or the private development tasks, to which the rule does not apply.
    Exempt,
    /// Everything else: the framework, which registers no environment.
    Core,
}

/// Which half of an environment a crate is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Half {
    Common,
    Server,
    Client,
}

fn role(name: &str) -> Role {
    if let Some(environment) = name.strip_prefix("tomori-environment-") {
        Role::Environment(if environment.ends_with("-server") {
            Half::Server
        } else if environment.ends_with("-client") {
            Half::Client
        } else {
            Half::Common
        })
    } else if name == "tomori-server-application" {
        Role::App
    } else if name.starts_with("tomori-example-") || name == "tomori-bake" {
        Role::Exempt
    } else {
        Role::Core
    }
}

/// What builds a renderer or the GPU stack, which an environment's common and server crates must not: Tomori's renderer and the clients built on it, wgpu and what it is built from, and the headset's and windows' platforms.
const RENDERING: &[&str] = &[
    "tomori-render",
    "tomori-client-desktop",
    "tomori-client-spectator",
    "tomori-client-quest",
    "wgpu",
    "wgpu-core",
    "wgpu-hal",
    "naga",
    "ash",
    "openxr",
    "winit",
];

#[test]
fn packages_are_told_apart_by_their_names() {
    assert_eq!(
        role("tomori-environment-sky"),
        Role::Environment(Half::Common)
    );
    assert_eq!(
        role("tomori-environment-sky-client"),
        Role::Environment(Half::Client)
    );
    assert_eq!(
        role("tomori-environment-github-server"),
        Role::Environment(Half::Server)
    );
    assert_eq!(
        role("tomori-environment-farmyard"),
        Role::Environment(Half::Common)
    );
    assert_eq!(
        role("tomori-environment-farmyard-client"),
        Role::Environment(Half::Client)
    );
    assert_eq!(role("tomori-environment"), Role::Core);
    assert_eq!(role("tomori-server"), Role::Core);
    assert_eq!(role("tomori-server-application"), Role::App);
    assert_eq!(role("tomori-example-headset"), Role::Exempt);
}

/// Tomori's own environments' crates, each by its role, which the rule must find among the workspace's packages, so that one renamed out of the convention, which the rule would then take for core or skip, fails here rather than going unchecked.
const ENVIRONMENTS: &[(&str, Half)] = &[
    ("tomori-environment-farmyard", Half::Common),
    ("tomori-environment-farmyard-client", Half::Client),
    ("tomori-environment-github", Half::Common),
    ("tomori-environment-github-client", Half::Client),
    ("tomori-environment-github-server", Half::Server),
    ("tomori-environment-sky", Half::Common),
    ("tomori-environment-sky-client", Half::Client),
];

#[test]
fn the_rule_checks_every_one_of_tomoris_environments_crates() {
    let mut found: Vec<(String, Role)> = packages()
        .iter()
        .map(|package| package["name"].as_str().unwrap().to_owned())
        .map(|name| {
            let role = role(&name);
            (name, role)
        })
        .filter(|(_, role)| matches!(role, Role::Environment(_)))
        .collect();
    found.sort_by(|(left, _), (right, _)| left.cmp(right));
    let expected: Vec<(String, Role)> = ENVIRONMENTS
        .iter()
        .map(|(name, half)| ((*name).to_owned(), Role::Environment(*half)))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn an_environments_common_and_server_crates_build_no_renderer() {
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        if !matches!(role(name), Role::Environment(Half::Common | Half::Server)) {
            continue;
        }
        checked += 1;
        let rendering: Vec<String> = tree(name, "normal,build", &["--all-features"])
            .into_iter()
            .filter(|dependency| RENDERING.contains(&dependency.as_str()))
            .collect();
        assert!(
            rendering.is_empty(),
            "{name} depends on {rendering:?}; an environment's renderer belongs in its client crate"
        );
    }
    assert!(checked > 0, "no environment's common crate was found");
}

/// The render world is free of GPU code, so that a server, an environment's common crate and the tests that check culling on CI can build it without one, as `design/rendering.md` requires.
#[test]
fn the_render_world_builds_no_renderer() {
    let rendering: Vec<String> = tree("tomori-world", "normal,build", &["--all-features"])
        .into_iter()
        .filter(|dependency| RENDERING.contains(&dependency.as_str()))
        .collect();
    assert!(
        rendering.is_empty(),
        "tomori-world depends on {rendering:?}"
    );
}

#[test]
fn no_core_crate_depends_on_an_environment_or_an_app() {
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        if role(name) != Role::Core {
            continue;
        }
        checked += 1;
        // The dependencies named only by the `app` feature, which is Tomori's own app in a core crate whose package also builds it: the `tomori` executable and APK, and the `tomori-spectator` executable.
        let app: Vec<&str> = package["features"]["app"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|enabled| enabled.as_str()?.strip_prefix("dep:"))
            .collect();
        let named_elsewhere = |dependency: &str| {
            package["features"]
                .as_object()
                .unwrap()
                .iter()
                .filter(|(feature, _)| *feature != "app")
                .flat_map(|(_, enabled)| enabled.as_array().unwrap())
                .filter_map(Value::as_str)
                .any(|enabled| {
                    enabled == format!("dep:{dependency}")
                        || enabled.starts_with(&format!("{dependency}/"))
                        || enabled.starts_with(&format!("{dependency}?/"))
                })
        };
        for dependency in package["dependencies"].as_array().unwrap() {
            let dependency_name = dependency["name"].as_str().unwrap();
            let development = dependency["kind"].as_str() == Some("dev");
            match role(dependency_name) {
                Role::Environment(_) => {
                    // Only Tomori's own app may name an environment, optionally, through `app` alone, and never as a development dependency, as the apps' agreement is tested in `tomori-server-application`.
                    let through_app = dependency["optional"].as_bool() == Some(true)
                        && !development
                        && app.contains(&dependency_name)
                        && !named_elsewhere(dependency_name);
                    assert!(
                        through_app,
                        "{name} depends on {dependency_name}; register environments in an app, not in the core"
                    );
                }
                Role::App => panic!(
                    "{name} depends on {dependency_name}, which registers environments; test the apps in the app"
                ),
                Role::Core | Role::Exempt => {}
            }
        }
    }
    assert!(checked > 0, "no core crate was found");
}

/// The packages `name` builds, as `cargo tree` lists them, with `edges` and `options`, for every target.
fn tree(name: &str, edges: &str, options: &[&str]) -> std::collections::BTreeSet<String> {
    let mut arguments = vec![
        "tree",
        "--locked",
        "--package",
        name,
        "--edges",
        edges,
        "--target",
        "all",
    ];
    arguments.extend_from_slice(options);
    arguments.extend_from_slice(&["--prefix", "none", "--format", "{p}"]);
    cargo(&arguments)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// `package`'s features that do not turn on its `app` feature, directly or through another of its features: every feature but Tomori's own app.
fn features_without_app(package: &Value) -> Vec<String> {
    let features = package["features"].as_object().unwrap();
    // Whether `feature` turns on `app`, following the package's own features it turns on, which Cargo keeps free of cycles.
    fn enables_app(features: &serde_json::Map<String, Value>, feature: &str) -> bool {
        feature == "app"
            || features[feature]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .filter(|enabled| features.contains_key(*enabled))
                .any(|enabled| enables_app(features, enabled))
    }
    features
        .keys()
        .filter(|feature| !enables_app(features, feature))
        .cloned()
        .collect()
}

#[test]
fn without_their_app_no_core_crate_builds_an_environment() {
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        if role(name) != Role::Core {
            continue;
        }
        checked += 1;
        // Every feature but `app`, and its development dependencies too, so that a core crate reaching an environment through another crate, such as another core crate's own `app`, fails too.
        let features = features_without_app(&package).join(",");
        let mut options = vec!["--no-default-features"];
        if !features.is_empty() {
            options.extend_from_slice(&["--features", &features]);
        }
        let environments: Vec<String> = tree(name, "normal,build,dev", &options)
            .into_iter()
            .filter(|dependency| matches!(role(dependency), Role::Environment(_)))
            .collect();
        assert!(
            environments.is_empty(),
            "{name} without its app builds {environments:?}; register environments in an app, not in the core"
        );
    }
    assert!(checked > 0, "no core crate was found");
}

/// Whether `name` highlights code, which only a server does, as `design/projection.md` requires: Tomori's highlighter, tree-sitter, its grammars and highlighter, and syntect.
fn highlights(name: &str) -> bool {
    name == "tomori-highlight"
        || name == "syntect"
        || name == "tree-sitter"
        || name.starts_with("tree-sitter-")
}

/// Whether the workspace package `name` is built into a client: the client core, the scene, the renderer, the text, every client's own crate, an environment's common and client halves, and the example headset.
fn client(name: &str) -> bool {
    matches!(
        name,
        "tomori-client"
            | "tomori-scene"
            | "tomori-render"
            | "tomori-text"
            | "tomori-example-headset"
    ) || name.starts_with("tomori-client-")
        || matches!(role(name), Role::Environment(Half::Common | Half::Client))
}

#[test]
fn highlighting_is_built_by_the_server_and_never_by_a_client() {
    assert!(highlights("tree-sitter-rust") && highlights("syntect") && !highlights("tomori-scene"));
    assert!(
        client("tomori-client-quest")
            && client("tomori-environment-sky-client")
            && !client("tomori-server")
    );
    // The server highlights by default, so that the rule below checks something.
    assert!(
        tree("tomori-server", "normal,build", &[])
            .iter()
            .any(|name| highlights(name))
    );
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        if !client(name) {
            continue;
        }
        checked += 1;
        // Every feature, on every target, the headset's included, so that neither the APK nor any client grows with a grammar.
        let highlighting: Vec<String> = tree(name, "normal,build", &["--all-features"])
            .into_iter()
            .filter(|dependency| highlights(dependency))
            .collect();
        assert!(
            highlighting.is_empty(),
            "{name} builds {highlighting:?}; code is highlighted on the server, and a client is sent its spans"
        );
    }
    assert!(checked >= 10, "only {checked} client crates were found");
}

/// Whether `name` is a data source, which holds credentials and reaches the network, and so is read only by a server, as `design/data-sources.md` requires.
fn data_source(name: &str) -> bool {
    name == "tomori-prometheus"
}

#[test]
fn data_sources_are_read_by_servers_and_never_by_a_client() {
    // The rule's predicates tell a data source and a client apart, so that the rule below can fail.
    assert!(data_source("tomori-prometheus") && !data_source("tomori-protocol"));
    assert!(client("tomori-render") && !client("tomori-environment-github-server"));
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        if !client(name) {
            continue;
        }
        checked += 1;
        // A data source holds credentials and reaches the network, which `design/data-sources.md` keeps in the server, so no client builds one, with any feature, on any target.
        let sources: Vec<String> = tree(name, "normal,build", &["--all-features"])
            .into_iter()
            .filter(|dependency| data_source(dependency))
            .collect();
        assert!(
            sources.is_empty(),
            "{name} builds {sources:?}; data sources are read on the server, and clients are sent what they need"
        );
    }
    assert!(checked >= 10, "only {checked} client crates were found");
}

#[test]
fn an_environments_server_crate_is_built_only_by_servers() {
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        let Role::Environment(half @ (Half::Common | Half::Client)) = role(name) else {
            continue;
        };
        checked += 1;
        // A server crate holds what never reaches a client, such as credentials, and a common crate is shared by both halves, so neither builds a server crate, nor a common crate a client's.
        let halves: Vec<String> = tree(name, "normal,build", &["--all-features"])
            .into_iter()
            .filter(|dependency| match role(dependency) {
                Role::Environment(Half::Server) => true,
                Role::Environment(Half::Client) => half == Half::Common,
                _ => false,
            })
            .collect();
        assert!(
            halves.is_empty(),
            "{name} builds {halves:?}; an environment's server half stays in servers, and its client half in clients"
        );
    }
    assert!(
        checked > 0,
        "no environment's common or client crate was found"
    );
}

/// Whether `name` simulates physics, which only a server does, as `design/physics.md` requires: Rapier and what it brings.
fn simulates(name: &str) -> bool {
    matches!(name, "rapier3d" | "parry3d" | "nalgebra")
}

#[test]
fn physics_is_simulated_by_servers_and_never_by_a_client() {
    assert!(simulates("rapier3d") && !simulates("tomori-physics"));
    // The server simulates the farmyard's stones, so that the rule below checks something.
    assert!(
        tree("tomori-server-application", "normal,build", &[])
            .iter()
            .any(|name| simulates(name))
    );
    let mut checked = 0;
    for package in packages() {
        let name = package["name"].as_str().unwrap();
        if !client(name) {
            continue;
        }
        checked += 1;
        // Every feature, on every target, so that the APK never grows with the engine; but an environment's common crate
        // with its own, since its server side, which a server enables, is a feature of it.
        let common = matches!(role(name), Role::Environment(Half::Common));
        let features: &[&str] = if common { &[] } else { &["--all-features"] };
        let engine: Vec<String> = tree(name, "normal,build", features)
            .into_iter()
            .filter(|dependency| simulates(dependency))
            .collect();
        assert!(
            engine.is_empty(),
            "{name} builds {engine:?}; physics is simulated on the server, and clients mirror what it sends"
        );
    }
    assert!(checked >= 10, "only {checked} client crates were found");
}
