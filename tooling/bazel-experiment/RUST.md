# The Rust workspace under Bazel

Part of the Bazel experiment: the Cargo workspace (422 members, 1744 locked
third-party crates) built, tested and linted by Bazel 9 with rules_rust 0.75 and
crate_universe, next to the cargo build it does not replace. Nothing here is
wired into `just`, CI or deploys.

## Running it

Always go through the launcher, which pins Bazel (bazelisk from the repo's
nixpkgs) and writes the untracked `.bazelrc.user`:

```sh
tooling/bazel-experiment/bazel build //:local_stack_bins           # every run_local service binary
tooling/bazel-experiment/assemble_local_stack.sh <dir>             # ...laid out for --binaries-dir
just run_local --no-doppler --binaries-dir <dir> --instance <name> # boot the stack on them
tooling/bazel-experiment/bazel test //...                          # the tests that need no services
tooling/bazel-experiment/testdb.sh up                              # Postgres + Redis as CI sets them up
tooling/bazel-experiment/bazel test $(tooling/bazel-experiment/testdb.sh flags) //...  # every test
tooling/bazel-experiment/testdb.sh down
tooling/bazel-experiment/bazel build --config=clippy //...         # clippy, rust.just's flags
```

All Bazel state (output root, disk cache, repository cache, bazelisk) lives
under `~/.local/state/bazel-experiment/`; the disk cache is shared by every
worktree. No `nix develop` is needed: the launcher evaluates the dev shell once
per flake input change (`nix print-dev-env`, cached and GC-pinned) and hands
its toolchain environment to Bazel.

## Layout

| Path | What |
| --- | --- |
| `MODULE.bazel`, `.bazelrc`, `.bazelversion`, `REPO.bazel`, `BUILD.bazel` | Root module and flags (machine-neutral). |
| `tooling/bazel-experiment/bazel`, `bazelrc_user.py` | Launcher; writes `.bazelrc.user` (state paths, Nix toolchain env). |
| `bazel/rust/gen_build.py` | BUILD generator (checked in with its output). |
| `bazel/rust/crates.MODULE.bazel`, `cargo-bazel-lock.json` | crate_universe over `Cargo.lock` (generated / pinned). |
| `bazel/rust/annotations.MODULE.bazel` | Hand-written per-crate overrides (Cargo profile overrides). |
| `bazel/rust/defs.bzl`, `sqlx_cargo.sh`, `BUILD.bazel` | Feature-profile flag, shared rustc env, sqlx offline shim. |
| `bazel/rust/root_files.bzl` | Generated: root-owned files crates read, `.sqlx` groups, `//:local_stack_bins`. |
| `<member>/BUILD.bazel` (422) | Generated. |
| `tooling/bazel-experiment/assemble_local_stack.sh` | Build + lay out the `--binaries-dir`. |
| `tooling/bazel-experiment/testdb.sh` | Test Postgres/Redis containers and the flags that point Bazel at them. |
| `tooling/bazel-experiment/test_report.py` | Classifies a `bazel test --keep_going` log: passes, failures and why. |
| `tooling/bazel-experiment/per_process_test.sh` | Runs a built test target one process per test, as nextest does. |

## Regenerating BUILD files

```sh
nix develop -c python3 bazel/rust/gen_build.py           # or --check
```

Rerun after any `Cargo.toml`/`Cargo.lock` change, a new crate, a new
`include_str!`-style read outside a crate, or a new `.sqlx` query. Cost: about
1–1.5 minutes on solaris (five `cargo tree`/`metadata` resolutions, ~45 s, plus
a scan of every tracked `.rs`/`.sql` file, ~35 s, I/O bound). After a manifest
change crate_universe also re-splices on the next build
(`CARGO_BAZEL_REPIN=1 tooling/bazel-experiment/bazel build ...`): about 7
minutes for this workspace on a loaded machine.

### Repinning third-party crates

`bazel/rust/cargo-bazel-lock.json` pins crate_universe's splice of `Cargo.lock`.
crate_universe records `[patch.crates-io]` path crates (`vendor/*`) with absolute
paths, which would tie the lockfile to one checkout. After a repin, make it
portable again:

```sh
CARGO_BAZEL_REPIN=1 tooling/bazel-experiment/bazel query @crates//:all >/dev/null
python3 bazel/rust/portable_lock.py
```

`portable_lock.py` rewrites the paths relative to the workspace and recomputes
the lockfile's checksum (it asks crate_universe for the digest it expects).
`bazel/rust/rules_rust_relative_paths.patch` (a `single_version_override` in
`MODULE.bazel`) makes crate_universe resolve a relative path against the root
module. Upstreaming that patch would remove both pieces.

## How the Cargo build is mirrored

| Cargo | Bazel |
| --- | --- |
| `Cargo.lock`, 1744 crates | crate_universe `from_cargo` over the same lock and every member manifest; `Cargo.lock` is never rewritten. Hub repo `@crates`. |
| `[patch.crates-io]` → `vendor/` | Spliced by crate_universe as path crates (`local_crate_mirror`), see above. |
| workspace-hack (hakari) | Dropped: crate_universe resolves third-party features once for the whole workspace, which is what hakari approximates. |
| 422 members | One generated `BUILD.bazel` per member (`rust_library`/`rust_proc_macro` `:lib`, one `rust_binary` per bin, `cargo_build_script`, `rust_test`). |
| Feature resolution | Per feature profile, from `cargo tree` (below). |
| `[profile.dev]` + dev shell `CARGO_PROFILE_DEV_DEBUG=line-tables-only` | `--compilation_mode=fastbuild` (opt-level 0, debug assertions) plus `-Cdebuginfo=line-tables-only`. |
| `[profile.dev.package.turso_*] opt-level = 2` | `crate.annotation(rustc_flags = ["-Copt-level=2"])` in `annotations.MODULE.bazel`. |
| mold (dev shell RUSTFLAGS) | `-Clink-arg=-fuse-ld=mold` for target and exec rustc. |
| Toolchain 1.94.0 (`rust-toolchain.toml`) | `rust.toolchain(versions = ["1.94.0"], edition = "2024")`: rules_rust's downloaded rustc/clippy. |
| Nix dev shell (gcc wrapper, cmake, pkg-config, openssl, `NIX_*`) | `.bazelrc.user` hands the dev shell's toolchain variables to build scripts (`--action_env`), repository rules (`--repo_env`) and rustc (`extra_rustc_env`). |
| `SQLX_OFFLINE=true` + `.sqlx` caches | Same; see sqlx below. |
| `CARGO_PKG_*`, `CARGO_BIN_EXE_*` | Set by rules_rust or the generator. `CARGO_PKG_AUTHORS` is left out: no crate reads it, and it would copy contact details into BUILD files. |
| `CARGO_MANIFEST_DIR` | `/proc/self/cwd/<package>`, not rules_rust's sandbox path (see Tests). |

### Feature profiles

Cargo resolves features per invocation; Bazel builds one configuration. The
generator runs `cargo tree` four times and emits `select()`s on
`//bazel/rust:profile`:

- `local` (default): `cargo tree -e normal,build -p <each run_local package>
  --features <inventory.rs local_features>`, i.e. exactly `just run_local`'s one
  `cargo build`. 350 of 422 members are in that closure; the rest are
  `target_compatible_with` incompatible in this profile, so `//...` patterns skip
  them.
- `workspace`: `cargo build --workspace`.
- `test` (set by `bazel test` in `.bazelrc`): `cargo test --workspace`, with
  dev-dependencies. `rust_test` targets are incompatible outside it.
- `clippy` (set by `--config=clippy`): `cargo clippy --workspace --all-features
  --exclude sync_service`, rust.just's resolution (see Clippy below).

First-party features match cargo's exactly in each profile. Third-party crates
have one resolution (crate_universe's, over the whole workspace with default
features). Against the `local` build that adds features to 18 of the 957
third-party crates in the closure and removes none (measured with
`cargo tree -f '{p}|{f}'` against the lockfile): `arc_lock` on
parking_lot/lock_api, `wasm_js` on getrandom, `wasm-bindgen` on time, `alloc` on
the icu4x crates, `ansi-parsing`/`unicode-width` on console, serde support in
opentelemetry-proto, `time` on tracing-subscriber, `collections` on bumpalo,
`graphmap` on petgraph 0.6. All additive and inert on Linux.

The profile flag is part of the top-level configuration, so it does not change
the output directory (`bazel-out/k8-fastbuild` for all four): switching between
`bazel build` and `bazel test` reruns only the first-party crates whose features
differ, and third-party crates are shared. It does discard Bazel's in-memory
analysis cache (73k configured targets), costing a re-analysis.

### Build scripts

11 first-party build scripts (12 with workspace-hack's, which is dropped) run
as `cargo_build_script` with cargo's environment (`use_default_shell_env`, the dev shell's toolchain variables).
Files a script reads outside its package are declared by the generator:
`include_str!`-style reads are found by scanning sources, and the rest are
listed by hand in `BUILD_SCRIPT_DATA`/`COMPILE_DATA` in `gen_build.py`
(migrations for `macro_db_migrator`, `packages/starter-agent` for `agent_git`,
the SDK and code-mode sources for `code_mode_assets`). Two scripts were changed
to stop assuming they run from the crate directory (commit 52af7dfe5e4):
`agent_git` (`include_str!` relative to `CARGO_MANIFEST_DIR`) and
`universal_input` (reads `CARGO_MANIFEST_DIR` at run time).

One package doesn't build under Bazel: `cache-diff-fuzz`'s build script writes
a module into `OUT_DIR` that names another generated file by its absolute
`OUT_DIR` path (`#[path = "..."]`). The build script and rustc run in different
sandboxes, so the path is gone when rustc reads it. The generator makes the
package incompatible in every profile (`BAZEL_UNSUPPORTED`); it isn't in the
local stack, and `cargo clippy` still covers it. Fixing it means changing how
the crate includes its generated code; no Bazel setting does it.

`code_mode_assets` runs `bun packages/code-mode-sdk/scripts/generate.ts`
(TypeDoc over the TypeScript SDK). Bun resolves the symlinked sandbox inputs
back to the checkout and reads the checkout's `node_modules` from there, so
`node_modules` is an undeclared input (`bun.lock` stands in for it in the
action key). With a JS toolchain under Bazel this should take the SDK from
the JS side's output instead.

Third-party build scripts (aws-lc-sys and rdkafka-sys via cmake, openssl-sys via
pkg-config, ring, libsqlite3-sys, zstd-sys, libz-sys, the protobuf crates, and
the patched `vendor/` crates chrono-tz and utoipa-swagger-ui) build unchanged
with the dev shell's environment; none needed an annotation.
utoipa-swagger-ui takes Swagger UI from its `vendored` feature, so no build
script downloads anything.

### sqlx offline

Query macros read `.sqlx/query-<hash>.json` from `CARGO_MANIFEST_DIR/.sqlx`,
then from the workspace root, which they find with `$CARGO metadata`. Every
first-party rustc action gets `SQLX_OFFLINE=true` and `CARGO` pointing at
`bazel/rust/sqlx_cargo.sh`, which answers with the execution root
(`SQLX_BAZEL_ROOT=${pwd}`, substituted by rules_rust's process wrapper, so no
absolute path enters the action key). The generator hashes every string literal
and `.sql` file of a crate and gives the crate only the root `.sqlx` files it
uses (`//:sqlx_<crate>`, 131 groups), so preparing one query recompiles only the
crates that contain it. The two per-crate caches (`crates/teams/.sqlx`,
`crates/chat/.sqlx`) are package files and globbed.

Test binaries are the exception. Test code's queries have no `.sqlx` entries
by design (the Rust guardrails: tests compile against the live database), so
they don't compile offline. `--config=testdb` (Tests, below) switches only the
`rust_test` targets tagged `postgres` to `SQLX_OFFLINE=false` and
`DATABASE_URL` (`TEST_RUSTC_ENV` in `defs.bzl`). Libraries and the other tests
compile offline either way, so turning the database on or off rebuilds only
those test binaries.

## Sandboxing and what is loosened

Everything runs sandboxed, with these loosenings:

1. **processwrapper-sandbox, not linux-sandbox.** Bazel probes linux-sandbox by
   running `/bin/true` inside it; NixOS has no `/bin/true`, the probe fails and
   Bazel silently falls back to the symlink-forest sandbox: no mount, network
   or `/tmp` isolation, so undeclared absolute-path reads go unnoticed. The
   linux-sandbox binary itself works on this host. The fix is a `/bin/true` on
   the host (a NixOS config change, out of scope here) or a Bazel patch to
   probe with another binary.
2. **`--@rules_rust//cargo/settings:use_default_shell_env=True`.** Build
   scripts see the action environment (the dev shell's toolchain variables), as
   cargo's do. The variables are fixed by `.bazelrc.user`, not the caller's
   shell (`--incompatible_strict_action_env`).
3. **`code_mode_assets` reads the checkout's `node_modules`** (above).
4. **Repository rules use the host's `git`** for crate_universe's git
   dependencies; the dev shell has none. It affects fetching only, not action
   keys.

No target is tagged `no-sandbox`, `no-remote` or `local`.

## Remote-cache readiness

Action keys hold no absolute paths, user names or timestamps:

- The machine-specific state paths live only in startup/common flags
  (`.bazelrc.user`), which are not action inputs.
- Every value handed to actions from the dev shell is a `/nix/store` path,
  identical on any machine with this `flake.lock`; the dev shell's per-worktree
  `-rpath <worktree>/outputs/out/lib` is dropped and its derivation-specific
  `-frandom-seed=<hash>` replaced by a constant. `bazelrc_user.py` fails if a
  worktree path survives.
- The crate_universe lockfile has no absolute paths (above).
- sqlx gets the execution root through `${pwd}`.
- `CARGO_MANIFEST_DIR` is `/proc/self/cwd/<package>`, the same in every
  sandbox. rules_rust's default (`${pwd}/<package>`) is the per-action sandbox
  directory, which `env!` bakes into the output: a different binary on every
  build, so nothing downstream of it could hit a cache.

What still limits sharing beyond this machine:

- The `/nix/store` paths are inputs: cache hits need the same `flake.lock`, and
  remote *execution* needs workers with the same store paths (or a Nix-built
  toolchain image). A Bazel-native C toolchain and hermetic sysroot would remove
  that.
- The binaries' RUNPATH and dynamic linker are Nix store paths (that is what
  run_local's containers expect: they mount `/nix/store`).
- `code_mode_assets`' undeclared `node_modules`, and the processwrapper
  sandbox's blindness to undeclared reads.
- The `postgres` test binaries built with `--config=testdb` depend on the
  database schema, which is not an input; their keys hold the `DATABASE_URL`.
  Keep them out of a shared cache (or key them by the migrations) before
  sharing one.

The disk cache is shared by every worktree (`~/.local/state/bazel-experiment/disk-cache`).

## NixOS workarounds

- Bazel itself: bazelisk from the repository's nixpkgs (`nix build --inputs-from
  . nixpkgs#bazelisk`); the Bazel binary it downloads and rules_rust's
  downloaded rustc run through nix-ld.
- C toolchain: rules_cc's autodetected toolchain with `CC` = the dev shell's gcc
  wrapper, whose `NIX_*` variables are passed to every action that links.
- The dev shell's environment is evaluated once per flake input hash with
  `nix print-dev-env` and GC-pinned as a profile under the state directory, so
  the store paths the cache keys name can't be collected.
- Host `git` for repository rules; `/bin/true` (sandbox, above).

## Tests

`bazel test` builds in the `test` profile (`cargo test --workspace`'s
features, with dev-dependencies). The generator emits 535 `rust_test` targets
over 377 members: a `lib_test` per library (`cargo test --lib`) and one target
per integration test file, each with its package's features, its
dev-dependencies and, as runfiles, the binaries its sources name through
`CARGO_BIN_EXE_*`. Doc tests and benches are not built (CI's nextest doesn't
run doc tests either).

67 targets are tagged `manual`, so `//...` skips them, as nextest's default
filter (`.config/nextest.toml`) does: the `email_e2e` suite (needs the mail
emulators), the `connectors_e2e` integration tests (real test accounts), and
the OpenSearch content-search test (`test = false`). That leaves 468.

### What a test needs

Measured with a full run with no database (`bazel test --build_tests_only
//...` before the tag filters below existed) and one with `testdb.sh`, both at
b4b4cf991d9 (tests of the branch base 6dee2708d6c), and a run with no services
at all at 8ca920a8750:

| Targets | Count | Run by |
| --- | ---: | --- |
| Need no services | 328 | `bazel test //...` (327 of them; see below) |
| Need Redis on 127.0.0.1:6379 | 3 | `--config=testdb` |
| Need Postgres to compile: test code's `query!` has no `.sqlx` entry | 111 | `--config=testdb` |
| Need Postgres at run time only (`#[sqlx::test]`) | 26 | `--config=testdb` |

376 packages have tests; 256 need no service for any of them. Of the bench
crates, `//crates/macro_user_id:lib_test` needs nothing and
`//services/document_storage_service:lib_test` needs Postgres at run time.

`gen_build.py` tags a test target `postgres` when its sources use
`#[sqlx::test]`. That tags 138 targets: the 137 that need Postgres, plus
`agent_git:test_repo_create_spans`, which doesn't (the rule reads a package's
whole `tests/` directory, and a sibling test uses the database). The three
Redis tests (`macro_cache_client`, `macro_sha_count_client`, `rate_limit`) are
listed by hand and tagged `redis`. `.bazelrc` leaves both tags out of a plain
`bazel test` and builds only the tests it runs (`--build_tests_only`);
`--config=testdb` puts them back. Without the filter, the 111 compile failures
cost about 3.5 minutes on every run, because Bazel doesn't cache a failed
action. Only `postgres` targets compile against the database
(`TEST_RUSTC_ENV`), so the other 330 keep their binaries and cached results
when you switch between the two.

### Results at the branch base

Main was red at 6dee2708d6c; later main commits fixed what is marked below.

- `bazel test //...` with no services running, every test rerun
  (`--nocache_test_results`): 323 of 330 pass (that run predates the `redis`
  tag; the 3 Redis tests failed with connection refused). The other 4:
  `pptx_engine:lib_test` fails under `cargo test` too (fixed on main in
  85f89ec67cd), and `harnessd`, `macro_entrypoint` and `agent` fail because
  they share a process (below). `harnessd`'s `claude::` sign-in tests failed
  in 3 of 5 reruns of the target; alone, or one process per test (3 runs of
  22), they pass. The next `bazel test //...` ran only `pptx_engine`: the
  disk cache held passing results for the other three (same binary, same
  environment) from earlier runs, so a flaky test that has passed once
  stays green until its inputs change.
- With `testdb.sh`: 460 of 468 pass. The 8 failures:
  - 5 fail at the base and are fixed on main: `agent_code_mode`
    (beb3e17e544), `agent_harness_service` (be72379d4f7), `ai_tools`
    (a3d9182a866), `complete_graph` (e8d014e9ae3), `pptx_engine`.
  - `agent_harness:lib_test`: run as libtest runs it, all 653 tests in one
    process, about 30 `#[sqlx::test]`s fail in setup with `PoolTimedOut` and
    one hangs until Bazel's 300 s timeout, alone or in the full run. The same
    binary run one process per test, as CI's nextest runs it
    (`per_process_test.sh`, 8 at a time), passes 653 of 653 in 9 s.
    `cargo test -p agent_harness` also runs one process, so it should fail
    the same way (not tried). sqlx's process-wide test pool is the likely
    cause, not established.
  - `genai_telemetry` and `search_service`: tracing tests that depend on
    process-wide tracing state (the global subscriber, the callsite interest
    cache) that other tests in the same process change. Rerun 8 times one
    after another, `genai_telemetry` failed twice and `search_service` never;
    one process per test passes. `agent:lib_test` (twice) and
    `macro_entrypoint:lib_test` (once) failed the same way in runs without
    the database.

None of the 8 is caused by Bazel. The first full run, before the fixes in How
tests find their files and The test database, had 167 targets failing to build
and 111 failing, from a dead `CARGO_MANIFEST_DIR`, missing runfiles and the
missing database.

### How tests find their files

- **`CARGO_MANIFEST_DIR`.** rules_rust sets it to `${pwd}/<package>`, the
  action's sandbox directory, and `env!("CARGO_MANIFEST_DIR")` bakes that into
  the binary: the path is gone when the test runs, and differs on every build.
  The generator sets `/proc/self/cwd/<package>` instead. For rustc (and the
  proc macros and `include!` it runs) the working directory is the execution
  root; for a test, Bazel's runfiles root. Both hold the package at
  `<package>`. Linux-only (macOS has no `/proc`).
- **Runfiles.** Every test gets its whole package (`glob(["**"])`) plus the
  files outside it that its sources name (`include_str!`, `#[path]` modules,
  `#[sqlx::test(fixtures(...))]` paths, found by the generator's scan) and the
  hand-written `COMPILE_DATA` (the seed directory for
  `local_e2e_test_support`, the stack files `whatsapp_session_service`'s
  config test compares itself with). Library `.rs` files under `tests/` that
  library code names with `#[path]` are library sources (`cache-turso`). A
  library whose code reads `env!("CARGO_MANIFEST_DIR")` at run time carries
  its package as `data` in the test profile, so its dependents' tests see it
  too.
- **insta** resolves a snapshot as `INSTA_WORKSPACE_ROOT` + `file!()`;
  `TEST_ENV` sets it to `.` (the runfiles root) and `INSTA_UPDATE=no`, so a
  mismatch fails instead of writing a `.snap.new` into the runfiles tree.
  Update snapshots with `cargo insta`.

### The test database

`tooling/bazel-experiment/testdb.sh up` starts what CI's test job starts
(`code_check_cloud_storage.rs`): `pgvector/pgvector:pg14` with
`configure_postgres.sh`'s settings, data on a tmpfs, `macrodb` and `template1`
migrated (`#[sqlx::test]` clones template1), and `redis:7` on CI's port 6379
(several tests connect to `redis://127.0.0.1:6379` directly); Postgres is on
loopback port 55434. It takes about 9 s. `testdb.sh flags` prints:

- `--config=testdb --define=DATABASE_URL=...`: test binaries compile against
  the database (above).
- `--test_env=DATABASE_URL/REDIS_URI/REDIS_URL`: the tests' run-time URLs.
  CI writes a `.env` per crate (`just setup_test_envs`); a test's runfiles are
  not the crate directory, so the variables are passed directly.

`TESTDB_NAME`, `TESTDB_PG_PORT` and `TESTDB_REDIS_PORT` give a second
worktree its own pair (the tests that hard-code 6379 then fail).

`--config=testdb` also caps concurrency: libtest runs as many tests at once as
the machine has cores in every test target, and 24 targets at once on solaris
(96 cores) ran Postgres (600 connections) out, failing four crates with
`PoolTimedOut` and timing out `agent_harness`. 12 targets of 8 threads
(`--local_test_jobs`, `RUST_TEST_THREADS`) keep about 96 tests in flight.

Tests run with the dev shell's `PATH` plus the host's `git` (`.bazelrc.user`),
as `cargo test` in `nix develop` would; Bazel's default test `PATH` on NixOS
holds only `sh`.

### Differences from CI's test run

- CI runs `cargo nextest run --all-features --workspace --exclude
  sync_service`. The `test` profile resolves `cargo test --workspace`'s
  features, so code behind non-default features isn't tested; a fifth profile
  (`--all-features` with dev-dependencies) would close that.
- `sync_service` is excluded from CI's run but its `lib_test` is in `//...`.
- nextest runs each test in its own process; Bazel runs a test target's
  libtest binary once, tests as threads, as `cargo test` does. Three targets
  depend on the difference (above). A Bazel test runner that runs each test
  in its own process (the binary's `--list`, then `--exact <name>`) would
  match CI.
- No sharding: one action per target. `pptx_engine:test_corpus` is the long
  pole (86 s); `shard_count` would split it.

<!-- clippy and numbers below -->
