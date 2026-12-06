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
  redoes the crates whose features differ (`build.stack.after_test`,
  `test.rust.crates.after_build`).
- **Vitest failures are results.** The shards record failing tests as a
  cached result and the `_test` targets report them, so both sides exit
  non-zero on the same 9 pre-existing failing files; the head-to-head marks
  those rows failed rather than dropping them.
