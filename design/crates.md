# Crates

This describes how Tomori's workspace crates are named, versioned and published.

## Requirement

Every workspace crate except the private `bake/` package is named `tomori-` followed by its role, such as `tomori-protocol`, and lives in a folder under `crates/` named without the prefix, such as `crates/protocol`. Clients follow the same rule, with the role `client-<target>`, as `clients.md` requires: `tomori-client-quest` lives in `crates/client-quest`. An environment's crates are `tomori-environment-<name>`, its common crate, and `tomori-environment-<name>-server` and `-client`, its halves, as `environments.md` describes, such as `tomori-environment-sky` and `tomori-environment-sky-client`; `tomori-environment` alone is the interface of a server side. A program of Tomori's own that registers Tomori's own environments, and so cannot be in a core crate's package, is `tomori-<role>-application`: `tomori-server-application` in `crates/server-application`, whose executable is `tomori-server`. Examples of downstream crates are the exception: they build on the published crates as another project would (see `builders.md`), and each is named `tomori-example-` followed by what it builds, lives in `examples/` named without that prefix, such as `examples/server` for `tomori-example-server`, and is never published. Rust paths use the crate names, such as `tomori_protocol::ClientMessage`.

**Whole words, not abbreviations.** Every part of a crate's name is a whole word: `tomori-texture-generator`, not `-gen`; likewise `configuration`, not `cfg`, `utilities`, not `util`, and `command-line`, not `cli`. A name of a product, protocol or format is written as that name is, such as `opencode` in `tomori-backend-opencode` or `http` in Base's `base-http`, and `app` is an abbreviation too: `tomori-server-application`, not `tomori-server-app`. A published crate is never renamed for this alone, since crates.io keeps the old name and its users must move; one that breaks the rule is renamed before it is first published.

Names visible to people running Tomori do not change with package names: the server executable is `tomori-server`, built from `tomori-server-application` since November 2026, and its command-line interface is unchanged by packaging; the headset's library and executable are `tomori`, its Android application ID is `com.codeotaku.tomori`, and its APK is `tomori.apk`. The application ID moved once, from `io.github.ioquatix.tomori`, in November 2026, at the maintainer's decision; the new app installs beside the old one and is paired again (see `docs/naming.md`).

The crates are released together: they share one version, `[workspace.package] version` in the root `Cargo.toml`, one `releases.md` and one release tag. Every dependency of one workspace crate on another names that version as well as its path.

These crates are published to crates.io, and every one of them can be packaged and verified with `cargo publish --dry-run`:

| Crate | Why it is published |
| --- | --- |
| `tomori-protocol` | Every client and server needs it, including implementations outside this repository. |
| `tomori-client` | The client core, for other clients and for headset builds outside this repository, with the connection that a client's session drives. |
| `tomori-discovery` | Needed by `tomori-client` and the server. |
| `tomori-security` | Needed by `tomori-client` and the server. |
| `tomori-backend` | The interface other projects implement to add an agent backend. |
| `tomori-backend-opencode` | The default backend, needed by the server's `opencode` feature. |
| `tomori-environment` | The interface of an environment's server side, which the server runs and another project's environment crate implements, without depending on the server. |
| `tomori-physics` | Rigid-body physics for an environment's loose objects, taken with either hand, carried, thrown and stacked: bodies, static colliders and water, placements and their encoding, what a side shares, announces and is asked, and the client's mirror; and, behind its default `simulation` feature, which only a server builds, the world, on Rapier. It depends on no Tomori crate, and no core crate depends on it; an environment's common crate builds on it, as the farmyard's does. See `physics.md`. |
| `tomori-assets` | Environments' assets, loaded at runtime: content-addressed references, the library and sources that load them, a reader of glTF that treats every file as untrusted, models and their instances, the boxes and frustums what is drawn is culled by, free of GPU code. An environment's crate, Tomori's or another project's, builds on it; see `assets.md`. |
| `tomori-texture-generator` | Tiling surface textures generated in code from a seed, earth, stone, bark, grass, gravel and moss, each a base colour, its alpha its height, and a normal map, seamless, with every mip level, compressed to ASTC and BC7 in KTX2, the same bytes on every machine, which an environment's server side generates and serves by digest, as the farmyard's will, Tomori's or another project's; see `rendering.md`. |
| `tomori-world` | The render world, free of GPU code: what is drawn each frame, with its bounds, layers, lights and views, and what the eyes may see of it, which `tomori-render` draws from and environments submit to, and which a server or an environment's common crate can describe a static scene with, to bake its light; see `rendering.md`. |
| `tomori-speech` | Needed by the server's default `speech` feature. |
| `tomori-server` | The library that downstream servers build on through its builder, and that `tomori-server-application` builds Tomori's own server on; see `builders.md`. |
| `tomori-server-application` | `cargo install tomori-server-application`, for the `tomori-server` executable, which registers Tomori's own environments; see `builders.md`. |
| `tomori-text` | The bundled fonts and the glyph atlas, which `tomori-scene` lays text out with and `tomori-render` draws. |
| `tomori-highlight` | Needed by the server's default `highlight` feature: syntax highlighting of the agent's code panels, with tree-sitter and syntect, into spans of shared token kinds; see `projection.md`. |
| `tomori-prometheus` | A generic Prometheus data source for environments' server sides, which an environment's server crate, Tomori's or another project's, builds on with the endpoint, token and queries of its own application; see `data-sources.md`. |
| `tomori-environment-farmyard` | The farmyard's common crate: its identifier, version and label, its layout and its models, the beach's stones, built in code as `tomori-assets` models without the GPU, the chicken's asset, behaviours, controller and animator graph, the flock, and its server side, which needs no server crate, as it holds nothing server-only; `tomori-server-application` registers it, and its client crate draws it; see `farmyard.md`. |
| `tomori-environment-farmyard-client` | The farmyard's client half, its scenery, the chickens' client side and its teleport profile, which Tomori's own app and spectator register. |
| `tomori-environment-github` | The GitHub prototype's common crate, its identifier and version. |
| `tomori-environment-github-server` | The GitHub prototype's server half, with its GitHub client and token and `--github-repository`, which `tomori-server-application` registers. |
| `tomori-environment-github-client` | The GitHub prototype's client half, which Tomori's own app and spectator register. |
| `tomori-environment-sky` | Sky's common crate, its identifier and version, which `tomori-server-application` registers and its client crate presents it at. |
| `tomori-environment-sky-client` | Sky's renderer and its registration as a scenery, which Tomori's own app and spectator register, so that they can be published. Its interface changes when environments get a shared interface. |
| `tomori-scene` | The platform-neutral client, which every client crate and downstream headset builds on. |
| `tomori-render` | The renderers, among them models drawn skinned, and the `Scenery` that a downstream headset implements to draw an environment of its own. It depends on `tomori-assets` and `tomori-world`, never the reverse. |
| `tomori-client-desktop` | The desktop modes, which `tomori-client-quest`'s executable and builder run. |
| `tomori-client-spectator` | The spectator, `cargo install tomori-client-spectator` for its `tomori-spectator` executable, which `tomori-client-quest`'s executable runs too. |
| `tomori-client-quest` | The `tomori` library, with the headset's builder that downstream headsets build on (see `builders.md`), and the `tomori` executable. Tomori's own headset is also released as an APK. |

The client crates' interfaces are large and change with the environment framework (#75, #77); they stay 0.x, as every crate does, and their readmes say so.

These stay unpublished, with `publish = false`:

| Crate | Why it is not published |
| --- | --- |
| `tomori-example-server` | An example for downstream servers to follow; see `builders.md`. |
| `tomori-example-headset` | An example for downstream headsets to follow; see `builders.md`. |
| `tomori-bake` | Development tasks only. |

A published crate depends only on published crates and on crates.io packages, never on an unpublished crate, a path outside its folder or a Git repository. Each published crate has a description, license, repository, readme, keywords and categories, and ships `license.md`, linked from the repository root.

Every crate that does networking or asynchronous work uses one set of Base crates, at one version each across the workspace: `base-http` 0.4, with `base-http-server` for the server's listeners and `base-http-client` for clients, backends and data sources, `base-scheduler` 0.5 on its native backend, `base-scheduler-native`, and `base-endpoint` 0.3 for TLS. Their types, such as `base_scheduler::Cancellation`, appear in the interfaces of `tomori-environment` and `tomori-server`, so a downstream crate uses the same versions, and moving to a newer one is a breaking change that `releases.md` records.

## Rationale

Other projects need to build their own server and headset with their own environments, data sources and tools, without forking Tomori. That needs Tomori's crates on crates.io under names that cannot collide with other packages in its flat namespace, released at one version so that a downstream project can depend on a matching set. The short folder names keep paths in the repository readable, as Base's own workspaces do. The executable, library and Android names are what people and scripts already use, so packaging must not break them. Proposed in [#73](https://github.com/base-rs/tomori/issues/73) in November 2026; when to publish for the first time is still the maintainer's decision. The names were found free on crates.io on 2026-11-03; see `docs/naming.md`. Later in November 2026 the maintainer asked that crate names have no abbreviations, after the texture generator was first named `tomori-texture-gen` (#568): a whole word says what a crate is to someone who has not met the abbreviation. The maintainer counted `app` as an abbreviation too, so the unpublished `tomori-server-app` became `tomori-server-application`, with the executable still `tomori-server`; every crate in the workspace then met the rule.

The headset's library has a builder that other projects can use (see `builders.md`), so it and the crates it was split into are published, at the maintainer's decision on #132 in November 2026, once the builder and `examples/headset` had proved their interfaces. A published crate's optional and host-only dependencies must be published too, so publishing `tomori-client-quest` publishes the desktop and spectator crates that its executable runs. `tomori-environment-sky` was published although its interface will change with the environment interface planned in [#97](https://github.com/base-rs/tomori/issues/97), because `tomori-render` depended on it for Tomori's own scenery: the maintainer chose that over moving Tomori's Sky registration into an unpublished application package, in November 2026. Later in November 2026 the maintainer agreed that environments register themselves with Tomori's own programs rather than the core (see `environments.md`): `tomori-environment-sky` became Sky's common crate, its identity, without a renderer, and its renderer moved to `tomori-environment-sky-client`, which Tomori's published client crates' `app` features depend on, so it is published too; and the `tomori-server` executable moved to `tomori-server-application`, which is published so that `cargo install` keeps installing it. The GitHub prototype moved out of `tomori-server` and the apps into its three crates, which Tomori's published apps depend on, so they are published too.

## Scope

Workspace members, their manifests, and the Rust paths, scripts, workflows and documents that name them.

## Validation

- `cargo bake cargo:packages` lists exactly the published crates above, each at the workspace version.
- `cargo publish --workspace --dry-run --locked` packages and builds every published crate from its packaged sources.
- A crate's first upload, `cargo bake cargo:bootstrap PACKAGE`, follows the order of the crates' dependencies, including dev-dependencies that name a version, as crates.io needs them to exist; `readme.md`'s Releasing section lists it.
- Inspect each new crate's name: every part a whole word, or a product's, protocol's or format's name.
- Inspect the manifests: each crate except `bake/` inherits `version.workspace = true`, each dependency on another workspace crate carries `version` and `path`, and each published crate has the metadata above.
- `target/debug/tomori-server` and `target/debug/apk/tomori.apk` are what `cargo build -p tomori-server-application` and `bash scripts/android.sh build` produce.
