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
tooling/bazel-experiment/testdb.sh up                              # Postgres + Redis as CI sets them up (in nix develop)
tooling/bazel-experiment/bazel test $(tooling/bazel-experiment/testdb.sh flags) //...  # every test but `checkout`
tooling/bazel-experiment/testdb.sh down
tooling/bazel-experiment/bazel build --config=clippy //...         # clippy, rust.just's flags
```

All Bazel state (output root, disk cache, repository cache, bazelisk) lives
under `~/.local/state/bazel-experiment/`; the disk cache is shared by every
worktree. Bazel needs no `nix develop`: the launcher evaluates the dev shell
once per flake input change (`nix print-dev-env`, cached and GC-pinned) and
hands its toolchain environment to Bazel. `testdb.sh up` does need it, for
`sqlx` and `psql`.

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
1–1.5 minutes on the test machine (five `cargo tree`/`metadata` resolutions, ~45 s, plus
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
features, with dev-dependencies). The generator emits 584 `rust_test` targets
over 377 members: a `lib_test` per library (`cargo test --lib`, 377), a
`bin_test_<bin>` per binary whose own modules hold a test (`cargo test
--bins`, 49), and one target per integration test file (158), each with its
package's features, its dev-dependencies and, as runfiles, the binaries its
sources name through `CARGO_BIN_EXE_*`. Doc tests and benches are not built
(CI's nextest doesn't run doc tests either).

A binary's test target exists only when the walk from its `main.rs` through
`mod x;` declarations (and `#[path]`) finds a `#[test]`, `#[tokio::test]`,
`#[sqlx::test]`, `#[rstest]` or `#[test_case]`: a test binary for the other
100-odd binaries would run nothing and cost a compile and a link each. When
the walk can't find a module's file (openapi binaries declare modules inside
an inline `mod {}` block), the binary gets a test target anyway.

67 targets are tagged `manual`, so `//...` skips them, as nextest's default
filter (`.config/nextest.toml`) does: the `email_e2e` suite (needs the mail
emulators), the `connectors_e2e` integration tests (real test accounts), and
the OpenSearch content-search test (`test = false`). That leaves 517.

### What a test needs

Library and integration tests, measured with a full run with no database
(`bazel test --build_tests_only //...` before the tag filters below existed)
and one with `testdb.sh`, both at b4b4cf991d9 (tests of the branch base
6dee2708d6c), and a run with no services at all at 8ca920a8750:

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
(`TEST_RUSTC_ENV`), so the others keep their binaries and cached results
when you switch between the two.

The binary tests, added later: a `bin_test_*` is tagged `postgres` by its own
modules, since a service's `main.rs` tree rarely holds its library's
`#[sqlx::test]`s: when they use `#[sqlx::test]`, or when the package's tests
use the database and the binary's modules hold a `query!` macro (two did,
with a pool from a test helper, and failed to compile untagged) or weren't
all found. 18 of the 49 are tagged.

Four binaries' tests assume `cargo test`'s surroundings and are tagged
`checkout`, which every config leaves out (`CHECKOUT_TESTS` in
`gen_build.py`; run them with cargo). Bazel runs a test from its runfiles
tree: symlinks, not a git checkout, with the package one level down instead
of the working directory. `docx_unzip_handler` and
`search_processing_service` read `fixtures/` (and `./pdfium-lib/`) relative
to the working directory, `xtask_local` runs `hostname` (not on the test
`PATH`) and `git add` in the repository, and `xtask_workflows` reads files
from across the repository. A wrapper that changes into the package
directory before running the test binary would bring back the first two.

| Binary tests | Count | Run by |
| --- | ---: | --- |
| Need no services | 29 | `bazel test //...` |
| Need Postgres | 16 | `--config=testdb` |
| Need a checkout | 4 | cargo only |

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

On the final commit (287fe66137e) the same run passed 506 of 513 (the 4
`checkout` targets excluded, `cache-diff-fuzz` skipped). The 6 failures were the
5 fixed on main and `agent_harness:lib_test`; `genai_telemetry` and
`search_service` passed that time.

None of the 8 is caused by Bazel. The first full run, before the fixes in How
tests find their files and The test database, had 167 targets failing to build
and 111 failing, from a dead `CARGO_MANIFEST_DIR`, missing runfiles and the
missing database.

Binary tests, on top of 9418ea4c26e (tests of the same base):

- `bazel test //...`: the 29 pass, except
  `coding_agent_worker:bin_test_macrod`, which failed in 2 of 3 runs, each
  time in a different test: `herdr_09_...` spawning a binary it had just
  written (`ExecutableFileBusy`: another test thread forked while the file was
  open for writing), then one test failing and one hanging until Bazel's 300 s
  timeout. One process per test (`per_process_test.sh`, 16 at a time) passed
  429 of 429 in 21 s. It is the seventh in-process target.
- `testdb.sh`: 16 of 16 `postgres` binary tests pass.
- `seed_cli`'s tests look for `infra/local/certs/ca.pem` from the working
  directory up; it is in their runfiles now (`COMPILE_DATA`).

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
  config test compares itself with, the local CA for `seed_cli`). Library `.rs` files under `tests/` that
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

The containers are named after the checkout
(`bazel-experiment-testdb-<dir>-<hash of its path>`), so `down` removes only
this worktree's. `up` refuses to start while they exist and removes what it
started if it fails; `flags` and `urls` (which `per_process_test.sh` reads)
refuse unless both are running, and take the ports from the containers.
`TESTDB_NAME`, `TESTDB_PG_PORT` and `TESTDB_REDIS_PORT` give a second worktree
its own pair (the tests that hard-code 6379 then fail).

`--config=testdb` also caps concurrency: libtest runs as many tests at once as
the machine has cores in every test target, and 24 targets at once on the test machine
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
  libtest binary once, tests as threads, as `cargo test` does. Seven targets
  depend on the difference (above). A Bazel test runner that runs each test
  in its own process (the binary's `--list`, then `--exact <name>`) would
  match CI.
- No sharding: one action per target. `pptx_engine:test_corpus` is the long
  pole (86 s); `shard_count` would split it.

## Clippy

`bazel build --config=clippy //...` runs rules_rust's `rust_clippy_aspect` on
every first-party library and binary, built in the `clippy` profile (the
features of rust.just's `cargo clippy --workspace --all-features --exclude
sync_service`): 530 clippy actions. The flags are rust.just's: `-Dwarnings`,
`-Dclippy::disallowed_methods` and the root `clippy.toml`, plus the two lints
rust.just allows for `sync_service`, as a `rust_lint_config` on its targets
(`CLIPPY_ALLOW` in the generator). At 8ca920a8750 plus this commit's fixes,
the whole workspace passes. To check the flags are live, a `std::env::var`
call and a `&Vec<u8>` parameter added to `macro_user_id` failed the build with
`disallowed_methods` and `ptr_arg`.

Differences from rust.just:

- Build scripts aren't linted. Their binaries are `manual` targets, and the
  aspect lints only the targets a pattern names; `cargo clippy` lints
  `build.rs`.
- Tests aren't linted, as in rust.just (no `--all-targets`).
- The two `cargo clippy -p soup --no-default-features [--features ports]` runs
  aren't mirrored: a package has one feature set per profile. Two more
  profiles, or a transition on two extra soup targets, would add them.
- `notification`'s `docs` feature is off (`CLIPPY_UNRESOLVED`): it enables
  `aquamarine`, which crate_universe's resolution (default features) doesn't
  include.
- `cache-diff-fuzz` is skipped (Build scripts, above).

Clippy needs each dependency compiled. `cargo clippy` stops after metadata
(`.rmeta`) for every workspace crate; rules_rust, by default, gives the clippy
action its dependencies' full `.rlib`s, so every first-party crate is also
compiled with codegen in the clippy profile. rules_rust's pipelined
compilation (`--@rules_rust//rust/settings:pipelined_compilation=True`) lets a
library's clippy action take `.rmeta`s instead, but binaries still need
`.rlib`s, and `//...` has binaries that depend on most libraries. Tried once:
it changes every Rust action's key (a near-cold build, see Numbers), and
`//crates/email_e2e:email_e2e_stacks` then fails to compile, in a plain build
as well as under clippy (`E0463: can't find crate for email_e2e`, its own
library, although the `.rlib` is an input). Not investigated further;
pipelining stays off.

## Numbers

Measured on one 96-core Linux machine, shared with other sessions the whole time.
Bazel was capped at 24 or 32 jobs. Load is the 1-minute load average at the start
and end of a run. Every number is one run: read them as sizes, not
benchmarks (the experiment's benchmark task measures Bazel against cargo
properly). Logs are in `~/.local/state/bazel-experiment/rust-logs/`.

"Third-party warm" means the crates.io crates came from the output tree or
the disk cache; first-party crates were built in that run.

### Building and running the local stack

| What | Command | Commit | State | Wall | Critical path | Load |
| --- | --- | --- | --- | ---: | ---: | --- |
| Build, near cold | `bazel build //:local_stack_bins` | 8b468acba8b + d64f97e1ce4's fixes | 2338 actions run | 1625 s | 1331 s | |
| ...the last 11 actions | same | d64f97e1ce4 | `code_mode_assets` fixed | 395 s | 392 s | 53 |
| First build after the test and clippy commits | `bazel build --jobs=24 //:local_stack_bins` | 9418ea4c26e | 235 actions run | 638 s | 633 s | 33 → 62 |
| Nothing changed | same | 9418ea4c26e | | 2 s | 0 s | 62 |
| A comment added to a service's source (`document_storage_service/src/api.rs`) | same | 9418ea4c26e | 2 actions run | 272 s | 271 s | 62 → 98 |
| The comment removed | same | 9418ea4c26e | 2 disk cache hits | 38 s | 20 s | 98 → 102 |
| A comment added to a core crate (`macro_user_id/src/lib.rs`) | same | 9418ea4c26e | 235 actions run | 882 s | 870 s | 102 → 29 |
| The comment removed | same | 9418ea4c26e | 235 disk cache hits | 29 s | 26 s | 29 → 34 |
| `agent_git`'s build script reformatted | same | 30acfbdc930 | 14 actions run, 170 disk cache hits | 259 s | 256 s | 41 → 26 |
| Lay out the binaries | `assemble_local_stack.sh <dir>` | d64f97e1ce4 | built | 9 s | | |
| Boot the stack on them | `just run_local --no-doppler --binaries-dir <dir>` | d64f97e1ce4 | xtask not built | 519 s | | 74 |

The near-cold build stopped on `code_mode_assets` (fixed since), so its 1625 s
plus the 395 s that finished it overstate one clean build. The 395 s is one
chain: `code_mode_assets`' TypeDoc run, then the crates and binaries that embed
its output. The boot includes cargo building `xtask_local` itself and starting
the containers.

The edit rows are what a developer feels after `git pull` or one change:

- A service edit ran two actions, `document_storage_service`'s library and
  the binary's link, and the library compile is the 271 s critical path. A
  rustc action rebuilds its crate from scratch: rules_rust 0.75.0 has no
  setting for rustc's incremental compilation (`-Cincremental`), which cargo's
  dev profile uses, and nothing in that cache would be hermetic.
- An edit to `macro_user_id`, low in the graph, rebuilt 235 crates and
  binaries above it (882 s). The first row ran the same 235 actions:
  9418ea4c26e's clippy fix had changed `macro_user_id`.
- Reverting an edit is a disk cache hit for every action, so switching back
  and forth between branches costs seconds once both have been built.
- The load went from 62 to 102 during the service edit: other sessions'
  work, not this build (24 jobs, 2 actions).

### Tests

| What | Command | Commit | State | Wall | Critical path | Load |
| --- | --- | --- | --- | ---: | ---: | --- |
| No-database tests, first build | `bazel test //...` | b4b4cf991d9 | third-party warm, test binaries cold | 804 s | 529 s | 44 → 42 |
| Every test with the database | `bazel test $(testdb.sh flags) //...` | b4b4cf991d9 | service-free binaries built, Postgres ones cold | 1000 s | 343 s | 39 → 78 |
| Service-free tests, all rerun | `bazel test --nocache_test_results //...` | 8ca920a8750 + 9418ea4c26e's fixes | mostly built (594 actions ran, the 330 tests included) | 819 s | 277 s | 32 → 60 |
| Service-free tests, nothing changed | `bazel test //...` | 8ca920a8750 | results cached | 18 s | | |
| Database tests, nothing changed | `bazel test $(testdb.sh flags) //...` | 8ca920a8750 | results cached | 239 s | 236 s | |
| Back to the service-free tests | `bazel test //...` | 8ca920a8750 | results cached | 21 s | | |
| Service-free tests with the `redis` filter | `bazel test //...` | 9418ea4c26e | results cached | 21 s | 11 s | 59 → 62 |
| Binary tests added (50 targets, before the tag fixes) | `bazel test --keep_going //...` | 9418ea4c26e + binary tests | test binaries cold | 179 s | 174 s | 39 → 38 |
| `postgres` binary tests | `bazel test $(testdb.sh flags) <18 targets>` | same | cold | 110 s | 108 s | 49 → 72 |
| Service-free tests, binary tests included | `bazel test //...` | same | results cached (`pptx_engine` reran) | 4 s | 2 s | 35 → 34 |
| Service-free tests after `agent_git`'s build script changed | `bazel test --keep_going //...` | 30acfbdc930 | 18 actions run, 167 disk cache hits | 181 s | 175 s | 25 → 40 |
| Every test but `checkout`, same change | `bazel test --keep_going $(testdb.sh flags) //...` | 287fe66137e | 100 actions run (44 tests), 903 disk cache hits | 261 s | 219 s | 39 → 25 |

- The first row includes the 111 test binaries that failed to compile
  without a database (before the `postgres` tag).
- The database row with nothing changed reruns the 6 failing targets (failed
  results aren't cached); `agent_harness:lib_test` (211 s) is the whole
  critical path.
- For scale only: CI's `run tests` step (nextest over the whole workspace,
  Postgres tests included, on a larger dedicated runner) took 653 s in job
  145973923435. The Bazel runs above share a busy machine and run each target
  as one libtest process with as many threads as there are cores; nothing
  here measures the two the same way.

### Clippy

| What | Command | Commit | State | Wall | Critical path | Load |
| --- | --- | --- | --- | ---: | ---: | --- |
| Whole workspace | `bazel build --config=clippy --keep_going //...` | 8ca920a8750 | third-party warm, first-party cold in the clippy profile | 863 s | 796 s | 32 → 52 |
| Nothing changed | same | 9418ea4c26e's tree | | 2 s | | 58 |
| A lint error added to one library | `... //crates/macro_user_id:lib` | 9418ea4c26e's tree | | 6 s | 5 s | |
| Whole workspace, pipelined | `... --@rules_rust//rust/settings:pipelined_compilation=True` | 8ca920a8750 | every action key changed: near cold | 1556 s | 1122 s | 28 → 53 |
| Whole workspace after `agent_git`'s build script changed | `bazel build --config=clippy --keep_going //...` | 30acfbdc930 | 35 actions run, 758 disk cache hits | 235 s | 232 s | 40 → 32 |

The first run executed 980 actions (530 of them clippy) and found 3858 in the
action cache. Its one failure was `cache-diff-fuzz`'s build script (fixed
after, see Build scripts); everything else was linted. Its critical path is
92% of the wall time: the build is a long dependency chain, not short of
cores.

### Generator

- `gen_build.py`: 1–1.5 minutes (see Regenerating BUILD files).
- crate_universe repin after a manifest change: about 7 minutes.
- `testdb.sh up`: about 9 s.

## What doesn't work, and next steps

- **Per-test processes.** Bazel runs each test target as one libtest process,
  as `cargo test` does; CI's nextest runs one process per test. Seven targets
  fail or flake only in-process (`agent_harness`, `genai_telemetry`,
  `search_service`, `harnessd`, `macro_entrypoint`, `agent`, and
  `coding_agent_worker:bin_test_macrod`). A
  test runner that lists a binary's tests and runs each with `--exact` (what
  `per_process_test.sh` does by hand), or `shard_count` with libtest's
  sharding, would match CI.
- **linux-sandbox.** A `/bin/true` on the host (NixOS config) would turn on
  the real sandbox and catch undeclared reads the symlink sandbox misses.
- **Test features.** A fifth profile with `--all-features` and
  dev-dependencies would test what CI's nextest run tests.
- **Remote cache.** Key the `postgres` test binaries by the migrations (or
  keep them local) before sharing a cache; the rest is ready (Remote-cache
  readiness).
- **Pipelined compilation.** Find why `email_e2e_stacks` fails with it, then
  measure clippy and the stack build with it from the same starting state.
- **`cache-diff-fuzz`.** Generate its engine module so it doesn't name a file
  by absolute path.
- **soup clippy variants.** Two more profiles, or a transition, for rust.just's
  `-p soup --no-default-features` runs.
- **`checkout` tests.** A test wrapper that changes into the package
  directory would run `docx_unzip_handler`'s and `search_processing_service`'s
  binary tests; the two xtask ones need a real checkout and stay with cargo.
- **Incremental edits.** A one-crate edit recompiles that crate from scratch
  (272 s for `document_storage_service`). Splitting the big service crates,
  or a remote cache that has the result before you do, are the levers; the
  experiment's benchmark task compares it with cargo's incremental rebuild.
- **Merging with the JavaScript side.** `MODULE.bazel` doesn't yet have
  `include("//bazel:js.MODULE.bazel")`; it goes in when the JS work merges.
- **The stack boot.** The 519 s boot was measured once, before the test
  profile. Re-measure it, and the build, on the merged tree.
