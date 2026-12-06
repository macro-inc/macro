"""Benchmark scenarios, in the order `bench run all` runs them.

Placeholders (`@NAME@`) are filled by bench.py: JOBS, REPO, STATE, SCRATCH,
STACK_ARGS (run_local's exact `cargo build` arguments, from stack.py), COMMIT,
BAZEL, BAZEL_ROOT, CWD, LOG (this scenario's log file).

Cache states:
  cold-nocache  empty target/, compiler cache bypassed (RUSTC_WRAPPER unset)
  cold-kache    empty target/, the shared kache store as the dev shell uses it
  first         a warm-up run, recorded but flagged (e.g. the first kache build
                of this commit, or the first vitest run filling its cache)
  warm          nothing changed since the last run (no-op)
  incremental   one unique, real edit applied before the run, reverted after
  fresh-worktree  a new `git worktree` of this commit, shared caches warm

Edited files (picked with pick_crates.py; reasons in README.md):
  leaf  services/document_storage_service/src/lib.rs  (28k-line service crate,
        no workspace dependents)
  core  crates/macro_user_id/src/lib.rs  (186 direct / 262 transitive workspace
        dependents, 225 of them in the local-stack closure)
  ts    apps/web/src/lib/core/block.ts  (imported by 215 web modules, has a test)
"""

from __future__ import annotations

import shlex
from dataclasses import dataclass, field


@dataclass
class Scenario:
    name: str
    cmd: str
    cache: str
    desc: str
    tool: str = "current"
    runs: int = 3
    warmup: int = 0
    prepare: str | None = None  # once, before all runs (unmeasured)
    setup: str | None = None  # before every run (unmeasured)
    teardown: str | None = None  # after every run (unmeasured)
    finish: str | None = None  # once, after all runs, even on failure
    cwd: str = "."
    env: dict = field(default_factory=dict)  # value None unsets the variable
    edits: list = field(default_factory=list)  # [(path relative to cwd, "rust"|"ts")]
    # [(path relative to the repo, old, new)]: applied before prepare, reverted after
    # finish. Never also edit a patched file.
    patches: list = field(default_factory=list)
    sizes: dict = field(default_factory=dict)  # label -> path, `du` after the run
    collect: str | None = None  # shell snippet whose stdout is stored on the line
    groups: list = field(default_factory=list)
    timeout: int = 3600
    stop_on_fail: bool = True
    # Bazel output root whose processes count towards bazel_server_cpu_s (default: the shared one).
    bazel_root: str | None = None

    def __hash__(self) -> int:
        return hash((self.name, self.tool))


LEAF = "services/document_storage_service/src/lib.rs"
CORE = "crates/macro_user_id/src/lib.rs"
TS = "apps/web/src/lib/core/block.ts"

# run_local's service build (cargo_build.rs), without --timings.
STACK_BUILD = "SQLX_OFFLINE=true cargo build @STACK_ARGS@"
WS_BUILD = "SQLX_OFFLINE=true cargo build --workspace"
# cargo_build.rs installs these when missing: code_mode_assets' build script
# bundles the SDK with them.
JS_DEPS = (
    "{ [ -d node_modules ] || bun install --frozen-lockfile; } && "
    "{ [ -d packages/sdk/node_modules ] || (\\cd packages/sdk && bun install --frozen-lockfile); }"
)
NOCACHE = {"RUSTC_WRAPPER": None}
# Per-run kache hits and misses come from kache's event log afterwards
# (kache_runs.py), not from `kache stats --last-build`: its sessions merge runs
# less than five idle minutes apart.
CLEAN_TARGET = "rm -rf target"

# code_mode_assets' build.rs lists packages/sdk/bun.lock among its
# rerun-if-changed inputs, but that file was deleted (fc6a8aa27ab). Cargo treats
# a missing input as changed, so every build reruns the bun generator and
# rebuilds code_mode_assets and the 7 crates above it in the local stack. The
# `*.fixedinput` scenarios point the entry at an existing file for the run, to
# show what a no-op and an edit cost without that bug.
FIXED_INPUT = (
    "crates/code_mode_assets/build.rs",
    '    "packages/sdk/bun.lock",\n',
    '    "packages/sdk/package.json", // bench: was the deleted packages/sdk/bun.lock\n',
)

INSTANCE = "bench-cargo"
# --traces off: leaves the machine-wide LGTM collector other stacks share alone.
RUN_LOCAL = f"just run_local --no-doppler --detach --instance {INSTANCE} --traces off"
STOP_LOCAL = f"just run_local stop --instance {INSTANCE}"
DESTROY_LOCAL = f"just destroy_local --instance {INSTANCE}"

FRESH = "@SCRATCH@/fresh-wt"
FRESH_ADD = f"git -C @REPO@ worktree add --detach {FRESH} @COMMIT@"
# The stack's containers leave root-owned files in the worktree (Wrangler state,
# Caddy data), which a plain `rm -rf` can't delete: hand them back first.
FRESH_CHOWN = (
    f"{{ [ ! -d {FRESH} ] || docker run --rm -v {FRESH}:/w alpine:3 "
    f'sh -c "find /w ! -user $(id -u) -prune -exec chown -R $(id -u):$(id -g) {{}} +"; }}'
)
FRESH_RM = (
    f"{FRESH_CHOWN}; git -C @REPO@ worktree remove --force {FRESH} 2>/dev/null; rm -rf {FRESH}; "
    "git -C @REPO@ worktree prune"
)
FRESH_INSTANCE = "bench-fresh"


def in_fresh_shell(cmd: str) -> str:
    """Run cmd in the new worktree's own dev shell, as a developer would.

    The outer shell's environment is tied to this worktree (NIX_LDFLAGS carries
    its path as an rpath, which also reaches link lines), so a build in the new
    worktree enters that worktree's shell; the entry is part of the time.
    """
    return f"nix develop {FRESH} --command bash -c {shlex.quote(cmd)}"


# Compile-time SQLx checks against the bench instance's Postgres, never the
# default instance the dev shell's DATABASE_URL points at (localhost:5432).
BENCH_DB = (
    "unset DATABASE_URL; eval \"$(cargo run --quiet --manifest-path Cargo.toml --target-dir target/xtask "
    f"-p xtask_local --features local-stack -- seed-env --instance {INSTANCE} | grep '^export DATABASE_URL=')\""
)

# Order: the most useful comparisons first, so a partial run is still a result;
# the scenarios that empty target/ for the whole workspace come last.
SCENARIOS: list[Scenario] = [
    # ------------------------------------------------------------ environment
    Scenario(
        "env.devshell",
        "nix develop @REPO@ --command true",
        "warm",
        "enter the Nix dev shell, tracked tree unchanged (warm-up = first entry at this commit)",
        warmup=1,
        groups=["env"],
    ),
    Scenario(
        "env.devshell.dirty",
        "nix develop @REPO@ --command true",
        "incremental",
        f"enter the Nix dev shell with one uncommitted edit to {LEAF}: Nix copies the tracked tree to the store",
        edits=[(LEAF, "rust")],
        groups=["env"],
    ),
    Scenario(
        "env.bun_install.noop",
        "bun install --frozen-lockfile",
        "warm",
        "bun install --frozen-lockfile at the root (packages/sdk is a workspace member) with node_modules present",
        prepare=JS_DEPS,
        warmup=1,
        groups=["env", "js"],
    ),
    # ------------------------------------------------------ local-stack build
    Scenario(
        "build.stack.cold.nocache",
        STACK_BUILD,
        "cold-nocache",
        "local-stack binaries from an empty target/, no compiler cache",
        prepare=JS_DEPS,
        setup=CLEAN_TARGET,
        env=NOCACHE,
        runs=1,
        timeout=7200,
        groups=["build", "cold"],
    ),
    Scenario(
        "build.stack.cold.cached",
        STACK_BUILD,
        "cold-kache",
        "local-stack binaries from an empty target/ through kache (warm-up = first kache build of this commit)",
        prepare=JS_DEPS,
        setup=CLEAN_TARGET,
        warmup=1,
        runs=3,
        timeout=7200,
        groups=["build", "cold"],
    ),
    Scenario(
        "build.stack.noop",
        STACK_BUILD,
        "warm",
        "local-stack binaries with nothing changed",
        prepare=JS_DEPS,
        warmup=1,
        groups=["build"],
    ),
    Scenario(
        "build.stack.incr.leaf",
        STACK_BUILD,
        "incremental",
        f"local-stack binaries after a one-line edit to {LEAF}",
        prepare=JS_DEPS,
        setup=STACK_BUILD,
        edits=[(LEAF, "rust")],
        groups=["build", "incr"],
    ),
    Scenario(
        "build.stack.incr.core",
        STACK_BUILD,
        "incremental",
        f"local-stack binaries after a one-line edit to {CORE}",
        prepare=JS_DEPS,
        setup=STACK_BUILD,
        edits=[(CORE, "rust")],
        groups=["build", "incr"],
    ),
    Scenario(
        "build.stack.noop.fixedinput",
        STACK_BUILD,
        "warm",
        "local-stack binaries with nothing changed, code_mode_assets' stale build input fixed for the run",
        prepare=JS_DEPS,
        patches=[FIXED_INPUT],
        warmup=1,
        groups=["build", "fixedinput"],
    ),
    Scenario(
        "build.stack.incr.leaf.fixedinput",
        STACK_BUILD,
        "incremental",
        f"local-stack binaries after a one-line edit to {LEAF}, stale build input fixed",
        prepare=JS_DEPS,
        setup=STACK_BUILD,
        patches=[FIXED_INPUT],
        edits=[(LEAF, "rust")],
        groups=["build", "incr", "fixedinput"],
    ),
    Scenario(
        "build.stack.incr.core.fixedinput",
        STACK_BUILD,
        "incremental",
        f"local-stack binaries after a one-line edit to {CORE}, stale build input fixed",
        prepare=JS_DEPS,
        setup=STACK_BUILD,
        patches=[FIXED_INPUT],
        edits=[(CORE, "rust")],
        groups=["build", "incr", "fixedinput"],
    ),
    # ------------------------------------------------------------- local stack
    Scenario(
        "run_local.fresh_instance",
        RUN_LOCAL,
        "warm",
        "run_local --detach to ready on a new instance (no volumes), binaries built; warm-up = first run in this worktree",
        prepare=f"{JS_DEPS} && {STACK_BUILD} && {DESTROY_LOCAL}",
        setup=DESTROY_LOCAL,
        teardown=STOP_LOCAL,
        finish=DESTROY_LOCAL,
        warmup=1,
        collect=f"just run_local status --instance {INSTANCE} --json 2>/dev/null | head -c 4000",
        groups=["run_local"],
    ),
    Scenario(
        "run_local.fresh_instance.fixedinput",
        RUN_LOCAL,
        "warm",
        "run_local --detach to ready on a new instance, code_mode_assets' stale build input fixed for the run "
        "(its no-op cargo build is otherwise most of the time). The patch dirties the tracked tree, so "
        "run_local's nix calls copy the tree first, as in any edited checkout: compare its stage times",
        prepare=f"{JS_DEPS} && {STACK_BUILD} && {DESTROY_LOCAL}",
        setup=DESTROY_LOCAL,
        teardown=STOP_LOCAL,
        finish=DESTROY_LOCAL,
        patches=[FIXED_INPUT],
        warmup=1,
        groups=["run_local", "fixedinput"],
    ),
    Scenario(
        "run_local.restart",
        RUN_LOCAL,
        "warm",
        "run_local --detach to ready on a stopped instance (volumes kept), nothing to build",
        prepare=f"{JS_DEPS} && {DESTROY_LOCAL} && {RUN_LOCAL} && {STOP_LOCAL}",
        teardown=STOP_LOCAL,
        finish=DESTROY_LOCAL,
        groups=["run_local"],
    ),
    Scenario(
        "run_local.rebuild.leaf",
        f"just run_local rebuild --instance {INSTANCE}",
        "incremental",
        f"run_local rebuild (the `r` hotkey) on a running stack after a one-line edit to {LEAF}",
        prepare=f"{JS_DEPS} && {DESTROY_LOCAL} && {RUN_LOCAL}",
        setup=f"just run_local rebuild --instance {INSTANCE}",
        edits=[(LEAF, "rust")],
        finish=DESTROY_LOCAL,
        groups=["run_local", "incr"],
    ),
    # ------------------------------------------------------------------- tests
    # SQLX_OFFLINE=true: these crates' tests need no database, and the flag keeps
    # the same fingerprints as the builds above (the dev shell's DATABASE_URL
    # would otherwise point SQLx at the default instance).
    Scenario(
        "test.rust.crates",
        "SQLX_OFFLINE=true cargo nextest run -p macro_user_id -p contacts_service --test-threads @JOBS@",
        "warm",
        "nextest for the core crate and a DB-free service crate; warm-up builds the test binaries",
        prepare=JS_DEPS,
        warmup=1,
        collect="grep -E '^ +Summary' @LOG@ | tail -1",
        groups=["test"],
    ),
    Scenario(
        "test.rust.incr.core",
        "SQLX_OFFLINE=true cargo nextest run -p macro_user_id --test-threads @JOBS@",
        "incremental",
        f"nextest -p macro_user_id after a one-line edit to {CORE}",
        prepare=JS_DEPS + " && SQLX_OFFLINE=true cargo nextest run -p macro_user_id --no-run",
        setup="SQLX_OFFLINE=true cargo nextest run -p macro_user_id --no-run",
        edits=[(CORE, "rust")],
        collect="grep -E '^ +Summary' @LOG@ | tail -1",
        groups=["test", "incr"],
    ),
    Scenario(
        "test.web.vitest",
        "\\cd apps/web && bunx vitest run --fsModuleCache --testTimeout=15000 --maxWorkers=@JOBS@",
        "warm",
        "apps/web Vitest suite (the `test` script, workers capped); warm-up fills the module cache. "
        "Unsharded, its main process passes Node's ~4 GB heap and aborts on this machine",
        prepare=JS_DEPS,
        warmup=1,
        stop_on_fail=False,
        collect="grep -E '^ +(Test Files|Tests) ' @LOG@ | tail -2 | tr -s ' ' | paste -sd ';'",
        groups=["test", "js"],
    ),
    Scenario(
        "test.web.vitest.shards",
        "\\cd apps/web && rc=0 && for s in 1 2 3; do "
        "bunx vitest run --fsModuleCache --testTimeout=15000 --maxWorkers=@JOBS@ --shard=$s/3 || rc=1; "
        "done; exit $rc",
        "warm",
        "the whole apps/web Vitest suite as CI splits it (web-app-tests.yml: 3 shards), "
        "one shard after another on this machine",
        prepare=JS_DEPS,
        warmup=1,
        stop_on_fail=False,
        collect="grep -E '^ +(Test Files|Tests) ' @LOG@ | tail -6 | tr -s ' ' | paste -sd ';'",
        groups=["test", "js"],
    ),
    Scenario(
        "test.web.incr",
        "\\cd apps/web && bunx vitest run --fsModuleCache --testTimeout=15000 src/lib/core/block.test.ts",
        "incremental",
        f"one Vitest file after a one-line edit to {TS}",
        prepare=JS_DEPS,
        edits=[(TS, "ts")],
        groups=["test", "js", "incr"],
    ),
    # ------------------------------------------------------------------ checks
    Scenario(
        "check.web.tsc",
        "bun run check",
        "incremental",
        f"tsc --noEmit for apps/web (root `check` script) after a one-line edit to {TS}",
        prepare=JS_DEPS,
        edits=[(TS, "ts")],
        stop_on_fail=False,
        groups=["check", "js", "incr"],
    ),
    Scenario(
        "check.web.lint",
        "\\cd apps/web && rc=0 && "
        "{ bunx biome ci --colors=off --no-errors-on-unmatched --error-on-warnings --threads=8 . || rc=1; } && "
        "{ bunx oxlint --type-aware --quiet --threads=8 || rc=1; }; exit $rc",
        "incremental",
        f"Biome and type-aware oxlint over the whole of apps/web, as //apps/web:biome and :oxlint run them "
        f"(`just check` runs both on changed files only), after a one-line edit to {TS}",
        prepare=JS_DEPS,
        edits=[(TS, "ts")],
        stop_on_fail=False,
        groups=["check", "js", "incr"],
    ),
    Scenario(
        "check.fast",
        "CHECK_BASE=HEAD just check",
        "incremental",
        f"just check (fmt, shear, biome, oxlint, ast-grep, checks/, PII) with one edit each to {LEAF} and {TS}",
        prepare=JS_DEPS,
        edits=[(LEAF, "rust"), (TS, "ts")],
        stop_on_fail=False,
        groups=["check"],
    ),
    Scenario(
        "check.rust",
        "just rust-check",
        "warm",
        "just rust-check (cargo check --workspace --all-features, then sync_service); warm-up = first check of this commit",
        prepare=JS_DEPS,
        warmup=1,
        timeout=7200,
        groups=["check"],
    ),
    Scenario(
        "check.rust.fixedinput",
        "just rust-check",
        "warm",
        "just rust-check with nothing changed, code_mode_assets' stale build input fixed for the run",
        prepare=JS_DEPS,
        patches=[FIXED_INPUT],
        warmup=1,
        timeout=7200,
        groups=["check", "fixedinput"],
    ),
    Scenario(
        "check.rust.incr.core",
        "just rust-check",
        "incremental",
        f"just rust-check after a one-line edit to {CORE}",
        prepare=JS_DEPS + " && just rust-check",
        setup="just rust-check",
        edits=[(CORE, "rust")],
        groups=["check", "incr"],
    ),
    Scenario(
        "check.clippy",
        "just clippy",
        "warm",
        "just clippy (workspace --all-features plus the sync_service and soup variants), nothing changed; warm-up = first clippy of this commit",
        prepare=JS_DEPS,
        warmup=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["check"],
    ),
    Scenario(
        "check.clippy.fixedinput",
        "just clippy",
        "warm",
        "just clippy with nothing changed, code_mode_assets' stale build input fixed for the run",
        prepare=JS_DEPS,
        patches=[FIXED_INPUT],
        warmup=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["check", "fixedinput"],
    ),
    Scenario(
        "check.clippy.incr.core",
        "just clippy",
        "incremental",
        f"just clippy after a one-line edit to {CORE}",
        prepare=JS_DEPS + " && { just clippy || true; }",
        setup="just clippy || true",
        edits=[(CORE, "rust")],
        runs=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["check", "incr"],
    ),
    Scenario(
        "check.full",
        "CHECK_BASE=HEAD just check full",
        "incremental",
        f"just check full (adds tsc + workspace clippy) with one edit each to {LEAF} and {TS}; warm-up = first clippy of this commit",
        prepare=JS_DEPS,
        edits=[(LEAF, "rust"), (TS, "ts")],
        warmup=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["check"],
    ),
    # ------------------------------------------- fresh worktree, warm caches
    Scenario(
        "fresh.worktree_add",
        FRESH_ADD,
        "fresh-worktree",
        "git worktree add of this commit",
        setup=FRESH_RM,
        teardown=FRESH_RM,
        groups=["fresh"],
    ),
    Scenario(
        "fresh.devshell",
        f"nix develop {FRESH} --command true",
        "fresh-worktree",
        "first nix develop in a new worktree (flake source copy + eval)",
        setup=f"{FRESH_RM}; {FRESH_ADD}",
        teardown=FRESH_RM,
        groups=["fresh"],
    ),
    Scenario(
        "fresh.bun_install",
        "bun install --frozen-lockfile && (\\cd packages/sdk && bun install --frozen-lockfile)",
        "fresh-worktree",
        "bun install (root + packages/sdk) in a new worktree, bun's global cache warm",
        cwd=FRESH,
        setup=f"{FRESH_RM}; {FRESH_ADD}",
        teardown=FRESH_RM,
        groups=["fresh", "js"],
    ),
    Scenario(
        "fresh.stack_build",
        in_fresh_shell(STACK_BUILD),
        "fresh-worktree",
        "local-stack binaries in a new worktree (node_modules installed) through the shared kache, in its own dev shell",
        cwd=FRESH,
        setup=f"{FRESH_RM}; {FRESH_ADD} && \\cd {FRESH} && {JS_DEPS}",
        teardown=FRESH_RM,
        runs=2,
        timeout=7200,
        groups=["fresh"],
    ),
    Scenario(
        "fresh.run_local",
        in_fresh_shell(f"just run_local --no-doppler --detach --instance {FRESH_INSTANCE} --traces off"),
        "fresh-worktree",
        "run_local --detach to ready straight after git worktree add: dev shell, bun install, xtask, dependency-cache seed, kache build, boot",
        cwd=FRESH,
        setup=f"{FRESH_RM}; {FRESH_ADD}",
        teardown=in_fresh_shell(f"just destroy_local --instance {FRESH_INSTANCE}") + f"; {FRESH_RM}",
        runs=2,
        timeout=7200,
        collect=f"just run_local status --instance {FRESH_INSTANCE} --json 2>/dev/null | head -c 4000",
        groups=["fresh", "run_local"],
    ),
    # ------------------------------------------------- whole-workspace builds
    Scenario(
        "build.workspace.cold.nocache",
        WS_BUILD,
        "cold-nocache",
        "cargo build --workspace from an empty target/, no compiler cache",
        prepare=JS_DEPS,
        setup=CLEAN_TARGET,
        env=NOCACHE,
        runs=1,
        timeout=10800,
        groups=["build", "cold", "workspace"],
    ),
    Scenario(
        "build.workspace.cold.cached",
        WS_BUILD,
        "cold-kache",
        "cargo build --workspace from an empty target/ through kache (warm-up = first kache build of this commit)",
        prepare=JS_DEPS,
        setup=CLEAN_TARGET,
        warmup=1,
        runs=2,
        timeout=10800,
        groups=["build", "cold", "workspace"],
    ),
    Scenario(
        "build.workspace.noop",
        WS_BUILD,
        "warm",
        "cargo build --workspace with nothing changed",
        prepare=JS_DEPS,
        warmup=1,
        groups=["build", "workspace"],
    ),
    Scenario(
        "test.rust.workspace.build",
        f"{BENCH_DB} && cargo nextest run --workspace --exclude sync_service --tests --all-features --no-tests=pass --no-run",
        "warm",
        "compile every workspace test binary as CI's full run does (SQLx checked against the bench instance's Postgres); not run, see README",
        prepare=f"{JS_DEPS} && {DESTROY_LOCAL} && {RUN_LOCAL}",
        finish=DESTROY_LOCAL,
        runs=1,
        timeout=10800,
        stop_on_fail=False,
        groups=["test", "workspace"],
    ),
    # --------------------------------------------------------------- footprint
    Scenario(
        "footprint.current",
        "true",
        "warm",
        "disk used by target/, node_modules, the kache store and run_local's dependency cache",
        runs=1,
        sizes={
            "target": "@REPO@/target",
            "node_modules_root": "@REPO@/node_modules",
            "node_modules_sdk": "@REPO@/packages/sdk/node_modules",
            "node_modules_web": "@REPO@/apps/web/node_modules",
            "local_deps_cache": "~/.cache/macro/local-deps",
        },
        collect="kache stats --json 2>/dev/null | head -c 6000",
        groups=["footprint"],
    ),
]

# ----------------------------------------------------------------------- Bazel
# The same scenarios on the Bazel side, under the same names so summarize.py
# pairs them. Commands are the ones RUST.md and js/README.md document
# (launcher tooling/bazel-experiment/bazel, //:local_stack_bins, feature
# profiles //bazel/rust:profile=local|workspace|test|clippy, --config=clippy,
# the //apps/web js_run targets). .bazelrc caps Bazel at 32 jobs and 32 CPUs,
# the current side's BENCH_JOBS.
#
# The cold scenarios use their own state directory (@STATE@-cold: output root,
# Bazel server, dev-shell profile), so they never expunge this worktree's warm
# output base and the shared disk cache is only read. They keep the shared
# repository cache: Cargo's registry is warm on the current side too. Delete
# @STATE@-cold afterwards (`clean --expunge` with that state, then the dir).
BZ = "@BAZEL@"
BZ_STACK = "${BAZEL_STACK_TARGET:-//:local_stack_bins}"
BZ_COLD = "BAZEL_EXPERIMENT_STATE=@STATE@-cold @BAZEL@"
BZ_SHARED = "--repository_cache=@STATE@/repo-cache"
BZ_CORE_TESTS = "//crates/macro_user_id:lib_test"
BZ_TESTS = f"{BZ_CORE_TESTS} //services/contacts_service/..."
BZ_INSTANCE = "bench-bazel"
BZ_RUN = f"INSTANCE={BZ_INSTANCE} tooling/bazel-experiment/run_bazel_local.sh"
BZ_REBUILD = f"INSTANCE={BZ_INSTANCE} tooling/bazel-experiment/rebuild_bazel_local.sh"
BZ_STOP = f"just run_local stop --instance {BZ_INSTANCE}"
BZ_DESTROY = f"just destroy_local --instance {BZ_INSTANCE}"
BZ_VITEST = " ".join(f"//apps/web:vitest_{s}_test" for s in (1, 2, 3))
# A fresh worktree gets its own output base (keyed by the workspace path) and
# Bazel server under the shared output root: expunge it before the worktree
# goes, or every run leaves a server and gigabytes behind.
FRESH_BZ_EXPUNGE = (
    f"{{ [ ! -x {FRESH}/tooling/bazel-experiment/bazel ] || "
    f"(\\cd {FRESH} && tooling/bazel-experiment/bazel clean --expunge); }}"
)

BAZEL_SCENARIOS: list[Scenario] = [
    # ------------------------------------------------------- local-stack build
    Scenario(
        "build.stack.noop",
        f"{BZ} build {BZ_STACK}",
        "warm",
        "local-stack binaries with nothing changed (Bazel server warm); warm-up = first build of this commit",
        tool="bazel",
        warmup=1,
        timeout=7200,
        groups=["build"],
    ),
    Scenario(
        "build.stack.incr.leaf",
        f"{BZ} build {BZ_STACK}",
        "incremental",
        f"local-stack binaries after a one-line edit to {LEAF}",
        tool="bazel",
        prepare=f"{BZ} build {BZ_STACK}",
        setup=f"{BZ} build {BZ_STACK}",
        edits=[(LEAF, "rust")],
        timeout=7200,
        groups=["build", "incr"],
    ),
    Scenario(
        "build.stack.incr.core",
        f"{BZ} build {BZ_STACK}",
        "incremental",
        f"local-stack binaries after a one-line edit to {CORE}",
        tool="bazel",
        prepare=f"{BZ} build {BZ_STACK}",
        setup=f"{BZ} build {BZ_STACK}",
        edits=[(CORE, "rust")],
        timeout=7200,
        groups=["build", "incr"],
    ),
    # ------------------------------------------------------------- local stack
    Scenario(
        "run_local.fresh_instance",
        BZ_RUN,
        "warm",
        "Bazel build (no-op) + assemble + run_local --binaries-dir to ready on a new instance; warm-up = first run",
        tool="bazel",
        prepare=f"{JS_DEPS} && {BZ} build {BZ_STACK} && {BZ_DESTROY}",
        setup=BZ_DESTROY,
        teardown=BZ_STOP,
        finish=BZ_DESTROY,
        warmup=1,
        collect=f"just run_local status --instance {BZ_INSTANCE} --json 2>/dev/null | head -c 4000",
        groups=["run_local"],
    ),
    Scenario(
        "run_local.restart",
        BZ_RUN,
        "warm",
        "Bazel build (no-op) + assemble + run_local --binaries-dir to ready on a stopped instance (volumes kept)",
        tool="bazel",
        prepare=f"{JS_DEPS} && {BZ_DESTROY} && {BZ_RUN} && {BZ_STOP}",
        teardown=BZ_STOP,
        finish=BZ_DESTROY,
        groups=["run_local"],
    ),
    Scenario(
        "run_local.rebuild.leaf",
        BZ_REBUILD,
        "incremental",
        f"Bazel build + assemble + `just stack update --binaries-dir` on a running stack after a one-line edit to {LEAF} "
        "(recreates every service container; see rebuild_bazel_local.sh)",
        tool="bazel",
        prepare=f"{JS_DEPS} && {BZ_DESTROY} && {BZ_RUN}",
        setup=BZ_REBUILD,
        edits=[(LEAF, "rust")],
        finish=BZ_DESTROY,
        timeout=7200,
        groups=["run_local", "incr"],
    ),
    # ------------------------------------------------------------------- tests
    Scenario(
        "test.rust.crates",
        f"{BZ} test {BZ_TESTS}",
        "warm",
        "the core crate's and contacts_service's tests, nothing changed (results cached); warm-up builds them",
        tool="bazel",
        warmup=1,
        groups=["test"],
    ),
    Scenario(
        "test.rust.crates.rerun",
        f"{BZ} test --nocache_test_results {BZ_TESTS}",
        "warm",
        "the same tests rerun (--nocache_test_results), binaries built: what nextest does on every run",
        tool="bazel",
        prepare=f"{BZ} test {BZ_TESTS}",
        groups=["test"],
    ),
    Scenario(
        "test.rust.incr.core",
        f"{BZ} test {BZ_CORE_TESTS}",
        "incremental",
        f"macro_user_id's tests after a one-line edit to {CORE}",
        tool="bazel",
        prepare=f"{BZ} test {BZ_CORE_TESTS}",
        setup=f"{BZ} test {BZ_CORE_TESTS}",
        edits=[(CORE, "rust")],
        groups=["test", "incr"],
    ),
    # Profile flips: `bazel test` builds first-party crates with the test
    # profile's features, `bazel build` with the local profile's.
    Scenario(
        "build.stack.after_test",
        f"{BZ} build {BZ_STACK}",
        "warm",
        "local-stack binaries, nothing edited, straight after `bazel test` of the core crate: the test profile "
        "gives first-party crates other features, so the build drops the analysis cache and redoes the crates "
        "whose features differ (disk-cache hits when it holds them)",
        tool="bazel",
        prepare=f"{BZ} build {BZ_STACK}",
        setup=f"{BZ} test {BZ_CORE_TESTS}",
        timeout=7200,
        groups=["build"],
    ),
    Scenario(
        "test.rust.crates.after_build",
        f"{BZ} test {BZ_TESTS}",
        "warm",
        "the core crate's and contacts_service's tests, nothing edited, straight after a local-stack build "
        "(the profile flip back; results cached)",
        tool="bazel",
        prepare=f"{BZ} test {BZ_TESTS}",
        setup=f"{BZ} build {BZ_STACK}",
        groups=["test"],
    ),
    Scenario(
        "test.web.vitest.shards",
        f"{BZ} test {BZ_VITEST}",
        "warm",
        "the three apps/web Vitest shards, nothing changed (results cached, failures included); "
        "warm-up = first run of this commit",
        tool="bazel",
        warmup=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["test", "js"],
    ),
    Scenario(
        "test.web.vitest.shards.incr",
        f"{BZ} test {BZ_VITEST}",
        "incremental",
        f"the three Vitest shards after a one-line edit to {TS}: every web source is an input of every shard, "
        "so all three rerun (the current side has no result cache: its warm run is this case)",
        tool="bazel",
        prepare=f"{BZ} test {BZ_VITEST} || true",
        edits=[(TS, "ts")],
        timeout=7200,
        stop_on_fail=False,
        groups=["test", "js", "incr"],
    ),
    Scenario(
        "test.rust.workspace",
        f"{BZ} test //...",
        "warm",
        "every test that needs no service (.bazelrc's tag filters), nothing changed: cached results; "
        "warm-up = first run of this commit",
        tool="bazel",
        warmup=1,
        timeout=10800,
        stop_on_fail=False,
        groups=["test", "workspace"],
    ),
    Scenario(
        "test.rust.workspace.rerun",
        f"{BZ} test --nocache_test_results //...",
        "warm",
        "every test that needs no service, rerun with binaries built",
        tool="bazel",
        prepare=f"{BZ} test //... || true",
        runs=1,
        timeout=10800,
        stop_on_fail=False,
        groups=["test", "workspace"],
    ),
    # ------------------------------------------------------------------ checks
    Scenario(
        "check.web.tsc",
        f"{BZ} build //apps/web:typecheck",
        "incremental",
        f"tsc --noEmit for apps/web (//apps/web:typecheck) after a one-line edit to {TS}",
        tool="bazel",
        prepare=f"{BZ} build //apps/web:typecheck || true",
        edits=[(TS, "ts")],
        stop_on_fail=False,
        groups=["check", "js", "incr"],
    ),
    Scenario(
        "check.web.lint",
        f"{BZ} build //apps/web:biome //apps/web:oxlint",
        "incremental",
        f"Biome and type-aware oxlint over apps/web after a one-line edit to {TS}",
        tool="bazel",
        prepare=f"{BZ} build //apps/web:biome //apps/web:oxlint || true",
        edits=[(TS, "ts")],
        stop_on_fail=False,
        groups=["check", "js", "incr"],
    ),
    Scenario(
        "check.clippy",
        f"{BZ} build --config=clippy //...",
        "warm",
        "clippy over every Rust target with rust.just's flags, nothing changed; warm-up = first run of this commit",
        tool="bazel",
        warmup=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["check"],
    ),
    Scenario(
        "check.clippy.incr.core",
        f"{BZ} build --config=clippy //...",
        "incremental",
        f"clippy over every Rust target after a one-line edit to {CORE}",
        tool="bazel",
        prepare=f"{BZ} build --config=clippy //... || true",
        setup=f"{BZ} build --config=clippy //... || true",
        edits=[(CORE, "rust")],
        runs=1,
        timeout=7200,
        stop_on_fail=False,
        groups=["check", "incr"],
    ),
    # ------------------------------------------- fresh worktree, warm caches
    Scenario(
        "fresh.stack_build",
        "tooling/bazel-experiment/bazel build //:local_stack_bins",
        "fresh-worktree",
        "local-stack binaries in a new worktree (node_modules installed): a new output base and Bazel server, "
        "the shared disk cache warm",
        tool="bazel",
        cwd=FRESH,
        setup=f"{FRESH_BZ_EXPUNGE}; {FRESH_RM}; {FRESH_ADD} && \\cd {FRESH} && {JS_DEPS}",
        teardown=f"{FRESH_BZ_EXPUNGE}; {FRESH_RM}",
        runs=2,
        timeout=7200,
        groups=["fresh"],
    ),
    Scenario(
        "fresh.run_local",
        in_fresh_shell(f"{JS_DEPS} && INSTANCE={FRESH_INSTANCE} tooling/bazel-experiment/run_bazel_local.sh"),
        "fresh-worktree",
        "straight after git worktree add: dev shell, bun install, Bazel build through the shared disk cache, "
        "assemble, run_local --binaries-dir to ready",
        tool="bazel",
        cwd=FRESH,
        setup=f"{FRESH_BZ_EXPUNGE}; {FRESH_RM}; {FRESH_ADD}",
        teardown=in_fresh_shell(f"just destroy_local --instance {FRESH_INSTANCE}")
        + f"; {FRESH_BZ_EXPUNGE}; {FRESH_RM}",
        runs=2,
        timeout=7200,
        collect=f"just run_local status --instance {FRESH_INSTANCE} --json 2>/dev/null | head -c 4000",
        groups=["fresh", "run_local"],
    ),
    # ------------------------------------------------- whole-workspace builds
    Scenario(
        "build.workspace.noop",
        f"{BZ} build --//bazel/rust:profile=workspace //...",
        "warm",
        "every Rust target (workspace profile) with nothing changed; warm-up = first build of this commit",
        tool="bazel",
        warmup=1,
        timeout=10800,
        groups=["build", "workspace"],
    ),
    # ------------------------------------------------- cold, own state dir
    Scenario(
        "build.stack.cold.cached",
        f"{BZ_COLD} build --disk_cache=@STATE@/disk-cache {BZ_SHARED} {BZ_STACK}",
        "cold-disk-cache",
        "local-stack binaries from an empty output base (own state dir, new server) through the shared disk cache",
        tool="bazel",
        prepare=f"{BZ_COLD} version",
        setup=f"{BZ_COLD} clean --expunge",
        bazel_root="@STATE@-cold/root",
        runs=2,
        timeout=7200,
        groups=["build", "cold"],
    ),
    Scenario(
        "build.stack.cold.nocache",
        f"{BZ_COLD} build --disk_cache= {BZ_SHARED} {BZ_STACK}",
        "cold-nocache",
        "local-stack binaries from an empty output base (own state dir, new server), no disk cache; "
        "downloads from the shared repository cache",
        tool="bazel",
        prepare=f"{BZ_COLD} version",
        setup=f"{BZ_COLD} clean --expunge",
        bazel_root="@STATE@-cold/root",
        runs=1,
        timeout=10800,
        groups=["build", "cold"],
    ),
    # --------------------------------------------------------------- footprint
    Scenario(
        "footprint.bazel",
        "true",
        "warm",
        "disk used by this worktree's output base, the shared output root (every worktree's), "
        "the disk cache, the repository cache and the assembled binaries",
        tool="bazel",
        runs=1,
        sizes={
            "output_root_all_worktrees": "@STATE@/root",
            "disk_cache": "@STATE@/disk-cache",
            "repo_cache": "@STATE@/repo-cache",
            "assembled_binaries": "@STATE@/binaries",
        },
        collect=f"b=$({BZ} info output_base 2>/dev/null) && echo \"output_base apparent=$(du -sb \"$b\" | cut -f1) "
        "disk=$(du -sB1 \"$b\" | cut -f1)\"",
        groups=["footprint"],
    ),
]

SCENARIOS += BAZEL_SCENARIOS
