# Rust development

Read this for backend changes in `crates/`, `services/`, or Rust tooling.
Return to the [repository guide](../../AGENTS.md) for other task guides.

## Before editing

- The Rust rules in [`.agents/rules/rust/`](../../.agents/rules/rust/) own the coding
  conventions, including errors, tracing, public docs, and test layout; the
  [config rule](../../.agents/rules/config-and-service-urls.md) owns configuration.
- Follow the [hexagonal architecture skill](../../.agents/skills/cloud-storage-hexagonal-architecture/SKILL.md)
  before changing backend Rust. Keep domain policy and authorization in domain
  services; inbound adapters call services and outbound adapters implement ports.
- Find the owning crate before adding logic. Do not grow catch-all crates or
  bypass the owning domain's APIs with direct database access.
- For queries, migrations, or SQLx failures, use [database development](database.md).

## Crates and dependencies

- `crates/` is grouped one level deep by feature (`crates/<group>/<crate>`);
  [`crates/AGENTS.md`](../../crates/AGENTS.md) lists the groups and the
  crates that stay at the top level. Put a new crate in its feature's group,
  with directory, package and lib name all the same snake_case name.
- Add a new crate to the root `Cargo.toml` `members` list (one per line, sorted),
  then run `just hakari`. It gives every crate another member
  depends on a root `[workspace.dependencies]` entry at its current path, drops
  entries nothing uses, and rewrites relative `path = "../x"` dependencies
  between members to `x = { workspace = true }`. A crate's first dependent can
  write a relative path; the command turns it into a root entry. Moving a crate
  needs only its `members` line changed; the same command updates the root
  entry. CI fails when the manifests drift from that.
- hakari owns the `workspace-hack = { version = "0.1", path = "../workspace_hack" }`
  lines; leave them as it writes them.
- A root entry with `default-features = false` turns defaults off for every
  dependent; dependents that need them say `default-features = true`.

## Environment

Run commands from the repository root inside `nix develop`, unless a guide says
otherwise. Nix supplies Cargo, the Rust toolchain, `just`, SQLx, and the other
build tools; see [local prerequisites](running-locally.md#shared-prerequisites).

Database-backed tests need running local Postgres (and Redis where used).
Crates with compile-time SQLx macros may need Postgres even to compile their
unit tests. Standalone pure-logic crates need no database setup.

- **Local machine:** use the database guide for test infrastructure, or
  [running locally](running-locally.md#run-the-local-stack) for the full product.
- **Cursor Cloud:** use [the Cloud entry points](cursor-cloud.md), not the local
  stack TUI. Run `bash .cursor/infra.sh` before DB-backed tests.

Use the repository's normal Cargo target setup and shared kache/sccache caches; never create per-task Cargo target directories under `~/.cache`, and remove large temporary artifacts when finished.

On hosts with RAM-backed `/tmp`, keep large temporary files on disk without overriding the normal Cargo target setup; delete only files whose ownership you have verified.

## Build, check and test

Run these through `just`, never as raw `cargo` commands: the recipes carry the
repository's flags and record each run with [`mj`](#build-telemetry). Arguments
after the recipe name go to the Cargo command it wraps. If a common action has
no recipe, add one to [rust.just](../../tooling/just/rust.just) (wrapped in
`mj`) rather than running Cargo directly, or say in your report that none
exists.

| Action | Command |
| --- | --- |
| Build one package | `just build -p <package>` (no arguments: the workspace's default members) |
| Type-check | `just rust-check -p <package>` (`--all-targets`, `--features ...` as needed); no arguments: the workspace, as CI does |
| Lint | `just clippy -p <package> --all-targets`; no arguments: the workspace, as CI does |
| Test one crate or service | `just rust-test -p <package>` (repeat `-p`; add a test name filter, `--features ...`, `-- --ignored`) |
| Database-backed tests | the same `just rust-test -p <package>`, with the local database up (`just setup_macrodb`; [database guide](database.md)) |
| Format | `just format` (`just format --check` to check only) |
| Change-scoped gate | `just check`: format, lint, code rules, PII, `cargo shear`; not a type check or test runner |
| Full gate | `just check full`: adds TypeScript checking and Rust clippy |
| SQLx offline cache | `just prepare_db` |
| Dependency metadata after a `Cargo.toml` change | `just hakari` |
| Lambda artifacts | `just build_lambdas`, or one service's `just services/<service>/build` |
| Web unit tests, type check | `just apps/web/test [<path>]`, `just apps/web/type-check` |

`cargo shear --fix` removes unused dependencies `just check` reports; list a
dependency needed only for a side effect (feature activation, linking) in its
manifest's `[package.metadata.cargo-shear] ignored` with a comment.

`just build`, `just rust-check` and `just clippy` use the SQLx cache
(`SQLX_OFFLINE=true`); `just rust-test` unsets it, because tests compile
against the live database. Do not export it for a session that will run tests.

Local `nix develop` shells build workspace crates incrementally, keep only line
tables as debug info, and link with mold on Linux, which makes rebuilds after an
edit much faster. To use a debugger, run `export CARGO_PROFILE_DEV_DEBUG=full`
first. CI sets `CI` and keeps none of these.

Local shells also cache compiled crates with [kache](https://github.com/kunobi-ninja/kache)
(`RUSTC_WRAPPER`, store in kache's default cache directory, local only). Its
cache is shared by every worktree on the machine, so a new worktree or a build
after `target/` was deleted reuses what others compiled. A workspace crate
rebuilt in a `target/` that already built it keeps incremental state instead,
so the edit loop stays incremental.

On Linux, the dev shell leaves its unused output directory out of the runtime
library search path (RUNPATH). The Nix compiler wrapper keeps native debug
paths relative to the checkout, so start a debugger at the repo root. The
mapping requires a path containing only ASCII letters, digits, `_`, `.`, `/`,
`+` and `-`. GCC uses the compiler wrapper's store path for its build seed,
so edits to unrelated shell hooks leave native archives reusable.

`kache stats` shows hit rates and
`kache clean --cache` empties the cache (a bare `kache clean` offers to delete
idle `target/` directories instead). kache also deletes the `target/` of a
worktree that no longer exists. To build without it, `export RUSTC_WRAPPER=`
after entering the shell.

After a kache upgrade, finish running builds and re-enter the local shell.
If you installed the login service, rerun `kache daemon install` so it points
to the new binary. Otherwise, run `kache daemon restart`. Verify the version
and a local restore with `kache doctor --probe`. Keep the existing cache.
New keys can miss once.

Check `kache stats --full` for frequent evictions. The default limit is 5%
of the cache volume, bounded between 5 and 100 GiB. To set a fixed cap on
a large volume, use `kache config set --global cache.local_max_size 512GiB`.
Choose a size that leaves room for builds. A fixed cap overrides
`cache.local_max_share`.

A crate the browser loads keeps its `cdylib` in a thin `<crate>_wasm` wrapper
(`pub use <crate>::*;`, built with `wasm-pack --out-name <crate>`), never on the
library itself: a library `cdylib` links an unused `.so` into every native build,
and two services built in one target dir overwrite each other's copy.
Wasm-pack uses the wrapper's Cargo package name for the generated npm name and
`--out-name` for the artifact filenames. Preserve both when reorganizing a
wrapper. An engine can keep its Rust library name and dependency alias while
using a distinct Cargo package name.

Gate wasm-only features such as `uuid/js` on
`[target.'cfg(target_arch = "wasm32")'.dependencies]`: enabled natively, they
change the feature set of a shared dependency and rebuild everything above it
whenever you switch between services.

For deployable Lambda artifacts, use `just build_lambdas` or the relevant
service's build recipe, e.g. `just services/document_text_extractor_service/build`.
Use `just --show <recipe>` to check prerequisites; do not assume all Lambdas
have the same build requirements.

Command definitions live in [rust.just](../../tooling/just/rust.just) and
[check.just](../../tooling/just/check.just).

### Build telemetry

Each heavy recipe runs its build, check or test command through
[`mj`](../../tooling/mj/AGENTS.md)
(`mj --name <key> --cpus <n> --mem <size> --io <n> --placement <any|local-only> -- <command>`),
which runs it unchanged and records its wall time, CPU, peak memory, IO,
pressure, expected resource sizes and kache hits to the local collector's
"Builds" Grafana dashboard. A raw `cargo` run is not counted. mj comes from the
dev shell.

## Time zone data

Rust code resolves IANA zones with `chrono-tz`, which the workspace patches to
[`vendor/chrono-tz`](../../vendor/chrono-tz/README-MACRO.md) so it bundles a
recent IANA tzdata release. When IANA changes the rules for zones Macro's users
are in, move to the new release with `vendor/chrono-tz/update-tzdata.sh`.
SQL `AT TIME ZONE` uses the database server's own tz data instead: on RDS it
changes only with a Postgres minor version upgrade, and in local and CI
containers with the image's `tzdata` package.

## sqlx-postgres

The workspace patches `sqlx-postgres` to
[`vendor/sqlx-postgres`](../../vendor/sqlx-postgres/README-MACRO.md), the
published 0.8.6 with upstream's fix for a transaction begin dropped
mid-flight, and a hard close that closes the socket without waiting on a TLS
server. Without the first, the pool hands out a connection still inside a
transaction; without the second, a connection whose release ping fails over
TLS keeps its pool slot until the process exits. Drop the copy once the
workspace is on sqlx 0.9.1 or later and upstream also handles a SAVEPOINT the
server refuses; the README names the tests that tell.

## sqlx-core

The workspace patches `sqlx-core` to
[`vendor/sqlx-core`](../../vendor/sqlx-core/README-MACRO.md), the published
0.8.6 with upstream's fix (`transact-rs/sqlx#4289`) for a `PoolInner::num_idle`
underflow race. Without it, a concurrent `try_acquire` can decrement `num_idle`
before `release` increments it, wrapping `usize` to `usize::MAX` and wedging
the pool maintenance task in a non-yielding 100% CPU spin. Drop the copy once
the workspace upgrades to a sqlx release that includes `#4289`; the README
names the regression tests that guard it.

## Crate layers

Put reusable packages in `crates/<group>/<name>`, or in one optional subgroup,
`crates/<group>/<subgroup>/<name>`, when a group has related clusters (a
subgroup holds only crates and families). A hexagonal family keeps
the domain models, ports, and services in `core/` (`<name>_core`), transport
adapters in `inbound/` (`<name>_inbound`), and I/O implementations in
`outbound/` (`<name>_outbound`). Operational binaries live in `cli/`
(`<name>_cli`). Type exporters live with their schema and OpenAPI exporters
with their routes. Keep guidance and shared assets at the family root.
Depend directly on the layers you use. Cargo features switch optional
behaviour within a layer. Services live at `services/<name>_service`.

Run `python3 checks/run.py` from the repository root to check package
placement, directory names, split families and their dependency boundaries.
Its workspace checks read manifests and record why a package is unsplit or
why a family has only one adapter side. See the
[repository checks guide](../../checks/README.md).

Core crates use ports and fakes in tests. Inbound and outbound crates from
any family are forbidden as core dependencies, including dev-dependencies.
Inbound and outbound crates may use the opposite adapter as a dev-dependency
within the same family.
Put integration tests that compose adapters across families in the package
that owns the wiring.

[`.config/layers.toml`](../../.config/layers.toml) assigns workspace
packages to dependency layers by directory glob. A crate in `core/`,
`inbound/`, `outbound/` or `cli/` takes that layer over the group's
`domain` or `platform` default. The pure `sync_service_bebop_schema`
wire-model package is explicitly `types` at
`services/sync_service/bebop_schema`. `cargo x deps` (and CI's
`cargo x deps --check`) prints the report after regenerating the dependency
artifacts, and fails on anything it lists below; allowed (baselined) edges
only print.

- **New crate:** if the report lists it as `unassigned`, add its directory to
  the layer it belongs in. A crate directory under a group (`crates/types/`,
  `crates/email/`, …) is placed by that group's glob.
- **`violation`:** a normal or build dependency from one layer into a layer it
  may not use. Cut the edge (move the shared types down into a `types` crate,
  or construct the adapter in the composition root). The `[[allow]]` entries
  (`from`, `to` package names and a `reason`) are the baseline from before the
  check became blocking; do not add new ones.
- **`stale allow`:** the edge is gone; delete the `[[allow]]` entry.
- **`unmatched path`:** a literal path names a crate that moved or was
  removed; update it.
- **`forbidden`:** a `core` crate turns on I/O: a package or feature its
  `[layer.forbid]` table lists (sqlx, reqwest, AWS SDKs, Redis, Kafka, axum,
  tokio `net`/`fs`/`process`, …).
  Move the code into the family's outbound crate behind a port, or depend on
  the other family's core. There are no allows for these.

Dev-dependencies are exempt, except that only dev-dependencies may point at
the `testing` layer.

## Test the affected packages

Use the package name from the affected `Cargo.toml`, not a guessed spelling of
its directory name. Run each affected package's tests before committing:

```bash
just rust-test -p <package>
```

`just rust-test` unsets `SQLX_OFFLINE` for the run. There is no
workspace-wide test recipe. Tests use the live local schema, not offline
query metadata. If a test reports missing SQLx cache data, follow the
[database troubleshooting workflow](database.md#troubleshooting);
do not enable offline mode to work around it.

CI runs `test` and `check` on a 32 vCPU, 64 GiB runner with no build job limit.
Don't lift the job limit on the 8 vCPU, 16 GiB runner by itself: linking many
large test binaries exhausts its memory and can lose the runner.

Keep tests in a sibling `test.rs` (CS-49). For example, `src/user.rs` declares:

```rust
#[cfg(test)]
mod test;
```

The tests themselves live in `src/user/test.rs` and can use `use super::*;`.
A file module can coexist with its directory; do not convert `user.rs` to
`user/mod.rs` just to add tests.

Update regression tests for changed behavior, including allow/deny cases for
authorization changes. Run relevant tests between batches of query changes and
refresh SQLx metadata as directed by the database guide. If you cannot run a
check, report the command and blocker rather than treating it as passed.
