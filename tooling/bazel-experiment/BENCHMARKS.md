# Bazel experiment: benchmarks

A harness that times the same developer workflows with today's tooling
(Cargo + kache + Bun + Nix + `just`) and with Bazel. Results are JSON lines in
[`results/results.jsonl`](results/results.jsonl); the analysis is in
[`results/SUMMARY.md`](results/SUMMARY.md).

## Run it

```sh
tooling/bazel-experiment/bench list                     # every scenario
tooling/bazel-experiment/bench run @current             # today's tooling, canonical order
tooling/bazel-experiment/bench run @bazel               # the Bazel side
tooling/bazel-experiment/bench run 'build.stack.*'      # both tools
tooling/bazel-experiment/bench run current:check.fast --runs 5
nix develop --command python3 tooling/bazel-experiment/kache_runs.py \
  > tooling/bazel-experiment/results/kache-runs.jsonl  # per-run kache hits and costs
python3 tooling/bazel-experiment/summarize.py > tooling/bazel-experiment/results/SUMMARY.md
```

`bench` enters `nix develop`, so the current side sees exactly the developer
shell. `BENCH_JOBS` (default 32) sets `CARGO_BUILD_JOBS`, Vitest's and
nextest's workers. The Bazel side caps itself at 32 jobs in `.bazelrc`. Full
output of every run goes to `~/.local/state/bazel-experiment/bench-logs/`.

Commit before a run, results included. Any changed tracked file makes every
`nix develop` in the run, `run_local`'s among them, copy the tree first (see
below), and the harness warns. For the same reason a run's lines wait in the
state dir and are appended to `results/results.jsonl` when `bench run` ends.

Each line records: scenario, tool, cache state, exact command, commit, wall,
user and sys seconds, max RSS, exit code, 1/5/15-minute load and CPU pressure
before and after, job cap, versions, and a timestamp. A failed run keeps its
last 40 log lines.

- **CPU** is `wait4()` on the measured shell: every descendant it reaped. A
  Bazel build runs in a server the client doesn't reap, so Bazel lines also
  carry `bazel_server_cpu_s`, the CPU every process under the Bazel output root
  used during the run. `run_local`'s build and services run in processes the
  measured shell never reaps, so its CPU column (about 2 s) counts only the
  client.
- **Max RSS** is the largest single process, not the sum.
- **Edits** append a unique private constant to a file, so no cache can
  already hold the result, and restore the file's bytes afterwards (also after
  a crash: the next `bench run` restores pending edits).
- **Patches** replace one snippet for a whole scenario (the `*.fixedinput`
  scenarios, below) and are restored the same way.
- **kache numbers** come from kache's own event log: `kache_runs.py` buckets
  its per-rustc events into each run's time window (hits, misses, and the time
  spent hashing, looking up, restoring and storing) into
  `results/kache-runs.jsonl`. `summarize.py` shows the hit rate.

## Scenarios

`scenarios.py` defines them, in run order (most useful first, so a partial run
is still a result). The local-stack build is exactly `run_local`'s cargo
invocation: `stack.py` reads the 21 non-opt-in services and their local
features from xtask's `inventory.rs`.

| cache state | meaning |
|---|---|
| `cold-nocache` | empty `target/` (or expunged output base), compiler cache off (`RUSTC_WRAPPER` unset / `--disk_cache=`) |
| `cold-kache` / `cold-disk-cache` | empty `target/` (expunged output base), shared cache on; scenario name `*.cold.cached` pairs them |
| `first` | a warm-up run: recorded, flagged `warmup`, left out of medians |
| `warm` | nothing changed since the previous run |
| `incremental` | one edit applied before the run, reverted after |
| `fresh-worktree` | a new `git worktree add` of the same commit; shared caches warm |

Scenario names ending in `.fixedinput` repeat a scenario with
`code_mode_assets`' stale build input fixed for the run (see below).

Edited files, picked from the workspace graph with `pick_crates.py`
(`results/crate-picks.json` has the counts):

- **leaf**: `services/document_storage_service/src/lib.rs`. A local-stack
  service no workspace crate depends on, and the largest (~28k lines): the
  common edit, and a large crate shows whole-crate rebuild cost (rules_rust is
  not incremental; Cargo is).
- **core**: `crates/macro_user_id/src/lib.rs`. 262 transitive workspace
  dependents (225 in the local stack) and 186 direct ones. `cowlike` has 268
  transitive but 12 direct: a small helper `macro_user_id` re-exports, rarely
  edited.
- **ts**: `apps/web/src/lib/core/block.ts`. Imported by 215 web modules, and
  has its own test.

## Decisions and departures

- `run_local` runs with `--traces off`: the machine-wide LGTM collector is
  shared by other stacks. Every instance is named (`bench-cargo`,
  `bench-fresh`, `bench-bazel`) and destroyed (containers and volumes) at the
  end of its scenario.
- Rust test scenarios set `SQLX_OFFLINE=true`, against the repository's "leave
  it unset for tests" guidance. The chosen crates' tests need no database, the
  dev shell's `DATABASE_URL` points at the default instance, which other
  sessions own, and the flag keeps the build scenarios' fingerprints.
  `test.rust.workspace.build` compiles every test binary against the
  `bench-cargo` instance's Postgres instead. It doesn't run them, because
  some tests reach fixed localhost ports of the default instance (Redis and
  others).
- `just check` runs with `CHECK_BASE=HEAD` and one edit each to the leaf and
  ts files, so its scope doesn't depend on how far the branch is from
  `origin/main`. In the first `@current` session the results file was
  untracked and in that scope too.
- Fresh-worktree builds enter the new worktree's own dev shell (part of the
  time). The outer shell's `NIX_LDFLAGS` carries this worktree's path as an
  rpath, which reaches link lines.
- A stack leaves root-owned files in its worktree (Wrangler state under
  `services/*/.wrangler`, Caddy data), which `destroy_local` keeps and a plain
  `rm -rf` can't delete. The fresh-worktree cleanup hands them back with an
  `alpine:3` container before removing the worktree.
- The kache store is shared and over its size limit (about 152 GB against
  107 GB) and evicting, and other sessions build at the same time. "Warm kache"
  therefore means "as warm as it was".
- The machine has 96 threads and runs other agents' builds, so load stays high
  (often 80–110 on the 1-minute average). Each line records load and CPU
  pressure. Compare medians at similar load, and read single runs with care.
- The harness disables core dumps for everything it runs: an aborted Vitest
  run otherwise writes ~9 GB of cores into `apps/web` inside the measured time.

## What shapes today's numbers

Found while measuring; each changes what a number means.

- **A no-op Cargo build is not a no-op.** `crates/code_mode_assets/build.rs`
  lists `packages/sdk/bun.lock` among its generator inputs, but that file no
  longer exists (the SDK is a Bun workspace member and uses the root
  lockfile). Cargo reruns a build script whose `rerun-if-changed` path is
  missing, so every `cargo build` or `cargo check` that includes it reruns the
  Bun/TypeDoc generator (minutes under load) and recompiles the crate and the
  7 above it in the stack, among them `document_storage_service` and
  `agent_harness_service`. It
  inflates `build.stack.noop`, the incremental builds, every `run_local`
  start, `just rust-check` and `just clippy`. The `*.fixedinput` scenarios
  patch the entry to an existing file for the run, to show the cost without
  it; the head-to-head table shows both. The fix is one line in `build.rs`.
- **`nix develop` copies the tree.** On an unchanged commit it enters in
  about 6 s. With any tracked file changed, or on the first entry after a new
  commit, it first copies the tracked tree into the Nix store: 60–80 s here.
  `run_local`'s own Nix calls (computers, teammate runtime) pay the same.
  `env.devshell` and `env.devshell.dirty` measure both; a developer editing
  code is in the second case.
- **kache's stores wait on the file system here.** A miss stores inline,
  before rustc's caller sees it finish, and stores took 30–184 s while the
  units compiled in seconds. Their time doesn't depend on size: 13 stores from
  0 to 247 MB finished within 4 s of each other after about 150 s. The kache
  store and `target/` share one ZFS dataset whose module setting
  `zfs_bclone_wait_dirty=1` makes a block clone of just-written data wait for
  the next transaction-group sync. So the first cached cold build was slower
  than the uncached one despite a 94% hit rate, and every miss in a warm
  session pays that wait. It is a property of this host, not of kache or
  Cargo. `results/kache-runs.jsonl` has the breakdown per run.
- **The full Vitest suite doesn't run unsharded.** `bun run test` in
  `apps/web` aborts: Vitest's main process reaches Node's ~4 GB heap limit
  partway through. CI splits the suite into 3 shards
  (`.github/workflows/web-app-tests.yml`), so `test.web.vitest.shards` runs
  those 3 one after another; `test.web.vitest` is kept as the failing
  measurement it is.
- **`just rust-check` and `just clippy` redo a little work every time.**
  Their `sync_service` step passes different flags from the workspace step
  (`RUSTFLAGS` in `rust-check`, clippy `-A` arguments in `clippy`, both in
  `tooling/just/rust.just`), and every warm run recompiles `sync_service`
  (with `sync_router` and `sync_service_bebop_schema` under clippy), about
  10 s.
- **The first `bun install` reads a cold page cache** (minutes here, seconds
  after); `env.bun_install.noop` has a warm-up run.
- **The Cargo package cache is shared** with other sessions, so a check can
  wait on its lock ("Blocking waiting for file lock on package cache").

## Bazel side

The `bazel:*` scenarios run the commands `RUST.md` and `js/README.md`
document, through the launcher `tooling/bazel-experiment/bazel`, under the
current scenarios' names, so `summarize.py` pairs them; its `PAIRS` list adds
comparisons between differently named scenarios.

- **Same job cap.** `.bazelrc` sets `--jobs=32` and `--local_resources=cpu=32`,
  the current side's `BENCH_JOBS`. Web actions declare their CPUs against that
  budget: each Vitest shard runs 16 workers (so two shards run at once, where
  the current side runs the three one after another with 32), and Biome and
  oxlint 8 threads each, the same flags as the current-side `check.web.lint`.
- **Local stack.** `run_bazel_local.sh` builds `//:local_stack_bins`,
  `assemble_local_stack.sh` hard-links each output into a flat directory named
  by cargo bin, then it runs
  `just run_local --no-doppler --detach --binaries-dir <dir> --instance bench-bazel --traces off`.
  `rebuild_bazel_local.sh` is the Bazel flow's `just run_local rebuild`:
  run_local adopts a prebuilt set with `just stack update --binaries-dir` only
  when the directory's path changes, so rebuilds alternate between two
  directories, and adopting a set recreates every service container (Cargo's
  rebuild restarts only the services whose binaries changed).
- **Assembling cost the next build a re-hash** until fixed mid-run: a new hard
  link changes the output's ctime, so Bazel re-hashed every binary on the
  next build (about 6 s), and the interpreter check read each whole binary.
  `assemble_local_stack.sh` now leaves entries that already are the output
  and reads only the ELF headers; its `cquery` also names the build's feature
  profile (cquery inherits `.bazelrc`'s `test` options).
- **Cold builds** run in their own state directory (`bazel-experiment-cold`:
  output root, server, dev-shell profile), so this worktree's warm output base
  is never expunged. They keep the shared repository cache, as Cargo's
  registry is warm on the current side, and read the shared disk cache only
  for `build.stack.cold.cached`. The directory is deleted afterwards.
- **Fresh worktrees** get their own output base and server under the shared
  output root; the scenario expunges it before removing the worktree.
- **Test results are cached** in the output base and the shared disk cache, so
  a warm `bazel test` reports cached results, including ones another worktree
  produced. `*.rerun` scenarios pass `--nocache_test_results`. Tests tagged
  `postgres`, `redis` or `checkout` are filtered out by `.bazelrc`, as the
  current side doesn't run service-backed tests either.
- **Feature profiles share one output tree.** `bazel test` builds first-party
  crates with the `test` profile's features and `bazel build` with the
  `local` profile's, so switching between them drops the analysis cache and
  redoes the crates whose features differ. `build.stack.after_test` and
  `test.rust.crates.after_build` measure it; they are defined but have not
  run yet.
- **`//...` walks untracked directories.** A local stack leaves a root-owned
  Caddy data directory under `infra/local/generated/<instance>/`, and every
  `//...` pattern failed in under a second listing it until `REPO.bazel`
  ignored that directory. The runs it broke are left out of the summary.
- **Vitest failures are results.** The shards record failing tests as a
  cached result and the `_test` targets report them, so both sides exit
  non-zero on the same 9 pre-existing failing files; the head-to-head marks
  those rows failed rather than dropping them.

## Results

The head-to-head from `summarize.py` (all tables, warm-up runs and the disk
footprint are in [`results/SUMMARY.md`](results/SUMMARY.md)): median wall time
of the successful runs, with each side's run count, commit and median
1-minute load average (the host has 96 threads and is shared).

| scenario | current | current, input fixed | bazel | bazel / current | bazel / fixed |
|---|---|---|---|---|---|
| build.stack.cold.nocache | 11.3 min <sub>n=1 ecbbe189ed3 load 157</sub> | – | 8.8 min <sub>n=1 3dcce4adafe load 27</sub> | 0.78× | – |
| build.stack.cold.cached | 5.4 min <sub>n=3 ecbbe189ed3 load 103</sub> | – | 36.1 s <sub>n=1 3dcce4adafe load 24</sub> | 0.11× | – |
| build.stack.noop | 99.7 s <sub>n=3 ecbbe189ed3 load 127</sub> | 2.8 s <sub>n=3 b64e564971c load 26</sub> | 0.8 s <sub>n=3 0988b3c0d57 load 22</sub> | 0.01× | 0.28× |
| build.stack.incr.leaf | 64.9 s <sub>n=3 ecbbe189ed3 load 83</sub> | 35.7 s <sub>n=3 b64e564971c load 39</sub> | 3.2 min <sub>n=1 72116b65e51 load 18</sub> | 2.92× | 5.31× |
| build.stack.incr.core | 4.9 min <sub>n=3 ecbbe189ed3 load 66</sub> | 2.3 min <sub>n=3 b64e564971c load 61</sub> | 7.4 min <sub>n=1 72116b65e51 load 17</sub> | 1.51× | 3.21× |
| run_local.fresh_instance | 2.3 min <sub>n=3 ecbbe189ed3 load 58</sub> | 33.3 s <sub>n=3 b64e564971c load 29</sub> | 24.1 s <sub>n=3 b160192f764 load 23</sub> | 0.17× | 0.72× |
| run_local.restart | 4.2 min <sub>n=3 ecbbe189ed3 load 111</sub> | – | 23.3 s <sub>n=3 b160192f764 load 20</sub> | 0.09× | – |
| run_local.rebuild.leaf | 2.4 min <sub>n=3 ecbbe189ed3 load 52</sub> | – | 3.0 min <sub>n=3 b160192f764 load 18</sub> | 1.28× | – |
| test.rust.crates | 4.1 s <sub>n=3 ecbbe189ed3 load 50</sub> | – | 0.8 s <sub>n=3 0988b3c0d57 load 22</sub> | 0.20× | – |
| test.rust.incr.core | 3.6 s <sub>n=3 ecbbe189ed3 load 55</sub> | – | 5.5 s <sub>n=1 72116b65e51 load 16</sub> | 1.53× | – |
| check.web.tsc | 20.8 s <sub>n=3 ecbbe189ed3 load 84</sub> | – | 20.0 s <sub>n=1 8bf9f035882 load 16</sub> | 0.96× | – |
| check.clippy | 44.9 s <sub>n=3 ecbbe189ed3 load 34</sub> | 36.0 s <sub>n=3 b64e564971c load 24</sub> | 1.2 s <sub>n=1 8cdbd82a819 load 17</sub> | 0.03× | 0.03× |
| fresh.stack_build | 6.8 min <sub>n=2 ecbbe189ed3 load 104</sub> | – | 35.9 s <sub>n=1 0fd37dd2616 load 20</sub> | 0.09× | – |
| fresh.run_local | 7.1 min <sub>n=1 ecbbe189ed3 load 48</sub> | – | 3.0 min <sub>n=1 0fd37dd2616 load 18</sub> | 0.41× | – |
| build.workspace.noop | 74.8 s <sub>n=3 ecbbe189ed3 load 68</sub> | – | 1.9 s <sub>n=1 8cdbd82a819 load 23</sub> | 0.03× | – |
| test.web.vitest.shards | 6.3 min **failed** <sub>n=3 b64e564971c load 24</sub> | – | 0.9 s **failed** <sub>n=1 8bf9f035882 load 17</sub> | 0.00× | – |
| check.web.lint | 20.3 s <sub>n=1 8bf9f035882 load 30</sub> | – | 13.9 s <sub>n=1 8bf9f035882 load 21</sub> | 0.69× | – |
| check.clippy.incr.core | 2.5 min <sub>n=1 08411e203ee load 10</sub> | – | 8.3 min <sub>n=1 8cdbd82a819 load 19</sub> | 3.28× | – |
| test.rust.crates.rerun (bazel) vs test.rust.crates (current)¹ | 4.1 s <sub>n=3 ecbbe189ed3 load 50</sub> | – | 1.2 s <sub>n=3 0988b3c0d57 load 16</sub> | 0.28× | – |
| test.web.vitest.shards.incr (bazel) vs test.web.vitest.shards (current)¹ | 6.3 min **failed** <sub>n=3 b64e564971c load 24</sub> | – | 4.6 min **failed** <sub>n=1 8bf9f035882 load 17</sub> | 0.73× | – |

¹ test.rust.crates.rerun (bazel) vs test.rust.crates (current): both run every test: nextest has no result cache, so its warm run is a rerun
¹ test.web.vitest.shards.incr (bazel) vs test.web.vitest.shards (current): both run all three shards: Vitest has no result cache, and Bazel's edit invalidates every shard

How to read it:

- **"current, input fixed"** is the current tooling with the stale
  `code_mode_assets` build-script input patched for the run (the
  `*.fixedinput` scenarios, see above): what Cargo costs once that one-line
  fix lands. Where the column has a number, compare Bazel with it; the
  `current` column also pays the Bun/TypeDoc generator and 8 crate rebuilds
  on every build. `run_local.restart` and `run_local.rebuild.leaf` have no
  fixed-input variant, so their `current` numbers include that cost.
- **Load differs between sides.** Most `current` rows come from the first
  session, at a load of 50–160; the Bazel rows ran at 16–30 and the
  fixed-input rows at 24–61. High load slows the current side, so ratios
  against the `current` column flatter Bazel; `build.stack.cold.nocache`
  (load 157 against 27) is not a fair comparison.
- **n=1 rows are single runs**, taken for breadth: every cold and
  fresh-worktree row, the Bazel edits (`build.stack.incr.*`,
  `test.rust.incr.core`, `check.clippy.incr.core`), Bazel's clippy, tsc,
  workspace build and tests, and both sides' lint. Treat them as indicative.
- **Failed rows are real failures at this commit.** Both Vitest sides fail on
  the same 9 files. Bazel's `test.rust.workspace` fails on those shards and on
  `crates/pptx_engine`'s
  `edit::clipboard::test::slides_paste_across_decks_with_notes_and_layouts`,
  which `cargo test -p pptx_engine --lib` fails the same way: a failing test,
  not a Bazel difference. Bazel's 0.9 s `test.web.vitest.shards` is a cached
  result; the `.incr` pair row is the comparison that runs the tests.

What the numbers say:

- **Bazel is far faster when little or nothing changed**, because it keeps
  every output and action result and checks them in about a second: stack
  no-op 0.8 s (Cargo 2.8 s fixed), workspace no-op 1.9 s, clippy no-op 1.2 s
  (36 s), unchanged tests 0.8 s from cached results (nextest reruns them,
  4.1 s), a fresh `run_local` instance 24 s (33 s fixed) and a restart 23 s.
- **A shared cache makes new worktrees and output bases cheap.** A fresh
  worktree builds the stack in 36 s from the shared disk cache (Cargo with
  kache, 6.8 min) and boots `run_local` in 3.0 min (7.1 min), including
  `bun install`, Bazel's server start and cargo building `xtask_local`. An
  empty output base with the disk cache: 36 s (kache into an empty `target/`,
  5.4 min). With no cache at all: 8.8 min.
- **Bazel is slower on edits.** rules_rust compiles each crate in one rustc
  call without incremental compilation, so a one-line edit to
  `document_storage_service` (28k lines) recompiles its library and binary
  from scratch: 3.2 min against Cargo's 36 s (5.3×). An edit to
  `macro_user_id`, a core crate, reruns 235 actions:
  7.4 min against 2.3 min (3.2×). Clippy after that edit takes 8.3 min
  against 2.5 min (3.3×): the clippy profile compiles its dependencies in full
  (pipelining is off, see `RUST.md`), where `cargo clippy` only checks them.
  The tests of the edited crate take 5.5 s against 3.6 s.
- **`run_local` rebuild after a leaf edit** takes 3.0 min against 2.4 min: the
  Bazel compile above plus `just stack update` recreating every service.
- **Web checks are at parity or better:** tsc 20.0 s against 20.8 s;
  whole-tree Biome and oxlint 13.9 s against 20.3 s; the three Vitest shards
  after a TypeScript edit 4.6 min against 6.3 min (Bazel runs two 16-worker
  shards at once; the current side runs them one after another).
- **Disk.** The current side keeps 62 GiB in this worktree's `target/` plus a
  94 GiB shared kache store. Bazel keeps 34 GiB of output bases across all
  worktrees, a 40 GiB shared disk cache and a 4 GiB repository cache; this
  worktree's output base is 5 GiB. The assembled binary directories are hard
  links into the output base.

Not measured:

- The feature-profile switches (`build.stack.after_test`,
  `test.rust.crates.after_build`): defined, not run.
- Repetitions of the n=1 rows, and the current side's cold builds at the
  Bazel rows' load.
- A Bazel cold workspace build (`build.workspace.cold.*`), and Bazel
  counterparts of `check.fast`, `check.rust` and `check.full` (`just check`
  has no single Bazel equivalent; `//...` builds and `--config=clippy` cover
  its Rust parts).
- Service-backed tests (`postgres`, `redis`, `checkout` tags) on either side.
- `fresh.worktree_add`, `fresh.devshell`, `fresh.bun_install` and the `env.*`
  scenarios: the same commands on both sides.
