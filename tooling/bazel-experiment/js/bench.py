#!/usr/bin/env python3
"""JS/TS benchmarks of the Bazel experiment: plain Bun/tsc/Vitest commands
against their Bazel targets (bazel/js, apps/web/BUILD.bazel).

    tooling/bazel-experiment/js/bench.py list
    tooling/bazel-experiment/js/bench.py run 'tsc.*' --runs 3

Each run appends one JSON line to results.jsonl next to this file: scenario,
exact command, commit, wall/user/sys seconds (children of the measured shell;
for Bazel the client only, so CPU is not comparable), exit code, loadavg before
and after, timestamp. Output goes to <state>/js-bench/logs/.

Cache states, as in the bench worker's scenarios.py:
  cold        nothing reusable: the tool's caches removed; for Bazel a new,
              empty disk cache, a `bazel clean` output base and no Vitest
              module cache (repositories, the Bun package cache and the
              machine wasm cache kept, see `install.*` for the first two)
  warm        nothing changed since the previous run
  incremental one real edit to apps/web/src/lib/core/block.ts (the bench
              worker's TS file: imported by 215 web modules) applied before
              the run and reverted after
  fresh       a new git worktree of HEAD with the shared caches warm
              (`fresh-cleanup` removes it and its output base afterwards)
Runs inherit the caller's environment: run it from the Nix dev shell
(`nix develop -c tooling/bazel-experiment/js/bench.py ...`) so the plain
commands see the shell developers use.
"""

from __future__ import annotations

import argparse
import datetime as dt
import fnmatch
import json
import os
import resource
import shutil
import subprocess
import sys
import time
import uuid
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
STATE = Path(os.environ.get("BAZEL_EXPERIMENT_STATE", Path.home() / ".local/state/bazel-experiment"))
LOGS = STATE / "js-bench" / "logs"
RESULTS = HERE / "results.jsonl"
JOBS = int(os.environ.get("BAZEL_EXPERIMENT_JOBS", "16"))
# The launcher, relative to each run's working directory, so a fresh worktree
# runs its own (it rewrites that worktree's .bazelrc.user).
BAZEL = os.environ.get("BAZEL", "tooling/bazel-experiment/bazel")
TS = "apps/web/src/lib/core/block.ts"
COLD_DISK_CACHE = STATE / "scratch" / "js-cold-disk-cache"
FRESH_WT = STATE / "scratch" / "js-fresh-wt"
SHARDS = 3

# CI's three shards in a row (web-app-tests.yml): the whole suite in one
# process runs the main Vitest process out of heap.
VITEST = (
    f"ulimit -c 0; rc=0; for i in $(seq 1 {SHARDS}); do bunx vitest run --fsModuleCache --testTimeout=15000 "
    f"--maxWorkers={JOBS} --shard=$i/{SHARDS} || rc=1; done; exit $rc"
)
BIOME = "bunx --bun @biomejs/biome ci --colors=off --no-errors-on-unmatched --error-on-warnings --threads=8 ."
OXLINT = "../../node_modules/.bin/oxlint --type-aware --quiet --threads=8"
LOCAL_STACK_ENV = (
    "MODE=development NODE_ENV=production VITE_LOCAL_SERVERS=ALL VITE_LOCAL_BACKEND_ORIGIN=same-origin "
    "VITE_LOCAL_ONLY=true VITE_AI_EDITING_WORKER_URL=/ai-editing VITE_LOCAL_STACK=true"
)


@dataclass
class Scenario:
    name: str
    cmd: str
    cache: str
    tool: str
    desc: str
    cwd: str = "."
    setup: str | None = None  # before every run, unmeasured
    edit: bool = False
    runs: int = 3


def bz(targets: str, verb: str = "build") -> str:
    return f"{BAZEL} {verb} {targets}"


def bz_cold(targets: str) -> str:
    # An empty disk cache and output tree: every action runs.
    return f"{BAZEL} build --disk_cache={COLD_DISK_CACHE} {targets}"


COLD_BZ_SETUP = f"{BAZEL} clean && rm -rf {COLD_DISK_CACHE} {STATE}/vitest-modules"

# A new worktree of HEAD next to the state directory, sharing its caches: the
# Bun package cache, the repository (contents) cache, the disk cache and the
# machine wasm cache. Removed with its output base before each run and by
# `fresh-cleanup` after the last.
FRESH_SETUP = (
    f"{sys.executable} {Path(__file__).resolve()} fresh-cleanup; "
    f"git worktree add --detach {FRESH_WT} HEAD"
)
FRESH_TARGETS = "//apps/web:typecheck //apps/web:biome //apps/web:oxlint"
ALL_TARGETS = "//apps/web:typecheck //apps/web:vitest //apps/web:biome //apps/web:oxlint //apps/web:bundle_local_stack"

SCENARIOS = [
    # ---- tsc
    Scenario("tsc.plain", "bun run check", "warm", "plain", "root `check` script: tsc --noEmit over apps/web (tsc keeps no cache)"),
    Scenario("tsc.plain.incr", "bun run check", "incremental", "plain", f"the same after an edit to {TS}", edit=True),
    Scenario("tsc.bazel.cold", bz_cold("//apps/web:typecheck"), "cold", "bazel", "typecheck with empty action caches (wasm packages rebuilt too)", setup=COLD_BZ_SETUP, runs=1),
    Scenario("tsc.bazel.warm", bz("//apps/web:typecheck"), "warm", "bazel", "typecheck, nothing changed"),
    Scenario("tsc.bazel.incr", bz("//apps/web:typecheck"), "incremental", "bazel", f"typecheck after an edit to {TS}", edit=True),
    # ---- vitest
    Scenario("vitest.plain.cold", VITEST, "cold", "plain", "the `test` script, workers capped, module cache removed", cwd="apps/web", setup="rm -rf apps/web/.cache/vitest-modules", runs=1),
    Scenario("vitest.plain.warm", VITEST, "warm", "plain", "the same with its module cache warm", cwd="apps/web"),
    Scenario("vitest.plain.incr", VITEST, "incremental", "plain", f"the whole suite after an edit to {TS} (Vitest has no affected-only mode here)", cwd="apps/web", edit=True, runs=1),
    Scenario("vitest.bazel.warm", bz("//apps/web:vitest"), "warm", "bazel", "vitest action, nothing changed"),
    Scenario("vitest.bazel.incr", bz("//apps/web:vitest"), "incremental", "bazel", f"vitest action after an edit to {TS}", edit=True, runs=1),
    # ---- lint
    Scenario("biome.plain", BIOME, "warm", "plain", "biome ci over apps/web", cwd="apps/web"),
    Scenario("biome.bazel.warm", bz("//apps/web:biome"), "warm", "bazel", "biome action, nothing changed"),
    Scenario("biome.bazel.incr", bz("//apps/web:biome"), "incremental", "bazel", f"biome action after an edit to {TS}", edit=True),
    Scenario("oxlint.plain", OXLINT, "warm", "plain", "oxlint --type-aware --quiet over apps/web", cwd="apps/web"),
    Scenario("oxlint.bazel.warm", bz("//apps/web:oxlint"), "warm", "bazel", "oxlint action, nothing changed"),
    Scenario("oxlint.bazel.incr", bz("//apps/web:oxlint"), "incremental", "bazel", f"oxlint action after an edit to {TS}", edit=True),
    # ---- bundle
    Scenario("bundle.plain", f"{LOCAL_STACK_ENV} bun run --bun build", "warm", "plain", "the local stack's static bundle build (vite has no persistent cache)", cwd="apps/web", runs=1),
    Scenario("bundle.bazel.warm", bz("//apps/web:bundle_local_stack"), "warm", "bazel", "bundle action, nothing changed"),
    Scenario("bundle.bazel.incr", bz("//apps/web:bundle_local_stack"), "incremental", "bazel", f"bundle action after an edit to {TS}", edit=True, runs=1),
    # ---- everything at once
    Scenario("all.bazel.cold", bz_cold(ALL_TARGETS), "cold", "bazel", "every web target with empty action caches", setup=COLD_BZ_SETUP, runs=1),
    Scenario("all.bazel.warm", bz(ALL_TARGETS), "warm", "bazel", "every web target, nothing changed"),
    Scenario("all.bazel.incr", bz("--keep_going " + ALL_TARGETS), "incremental", "bazel", f"every web target after an edit to {TS}", edit=True, runs=1),
    # ---- a fresh worktree, shared caches warm (run after the targets above
    # were built at HEAD, so the disk cache holds their results)
    Scenario("fresh.plain", f"bun install --frozen-lockfile && (cd apps/web && WASM_PKG_CACHE_DIR=$HOME/.cache/macro-local/wasm-pkgs bun run dev:prepare) && bun run check && (cd apps/web && {BIOME} && {OXLINT})", "fresh", "plain", "new worktree: install (warm Bun cache), wasm packages (machine wasm cache), tsc, biome, oxlint", cwd=str(FRESH_WT), setup=FRESH_SETUP, runs=1),
    Scenario("fresh.bazel", f"{BAZEL} build {FRESH_TARGETS}", "fresh", "bazel", "new worktree: the same three checks from the shared disk and repository caches (new output base and server)", cwd=str(FRESH_WT), setup=FRESH_SETUP, runs=1),
    Scenario("fresh.bazel.all", f"{BAZEL} build {ALL_TARGETS}", "fresh", "bazel", "then, in that worktree, every web target (Vitest shards and the bundle restored from the disk cache)", cwd=str(FRESH_WT), runs=1),
    # ---- the install itself
    Scenario("install.plain", "rm -rf node_modules apps/*/node_modules packages/*/node_modules services/*/node_modules && bun install --frozen-lockfile", "warm", "plain", "bun install with a warm package cache, node_modules removed", runs=1),
    Scenario("install.bazel", f"{BAZEL} fetch --force --repo=@npm", "warm", "bazel", "the @npm repository refetched with a warm package cache (bun install --linker=hoisted --backend=hardlink)", runs=1),
]


def git(*args: str) -> str:
    return subprocess.run(["git", "-C", str(REPO), *args], capture_output=True, text=True, check=True).stdout.strip()


def apply_edit(n: int) -> tuple[Path, bytes]:
    path = REPO / TS
    original = path.read_bytes()
    path.write_bytes(original + f"\nexport const __benchEdit{n}_{uuid.uuid4().hex[:8]} = {n};\n".encode())
    return path, original


def run(s: Scenario, runs: int) -> None:
    LOGS.mkdir(parents=True, exist_ok=True)
    commit = git("rev-parse", "--short=11", "HEAD")
    dirty = bool(git("status", "--porcelain", "--untracked-files=no"))
    for i in range(runs):
        if s.setup:
            subprocess.run(s.setup, shell=True, cwd=REPO, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        edit = apply_edit(i) if s.edit else None
        log = LOGS / f"{s.name}-{dt.datetime.now():%Y%m%dT%H%M%S}-{i}.log"
        cwd = Path(s.cwd) if os.path.isabs(s.cwd) else REPO / s.cwd
        load_before = os.getloadavg()
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        start = time.monotonic()
        try:
            with log.open("w") as out:
                code = subprocess.run(s.cmd, shell=True, cwd=cwd, stdout=out, stderr=subprocess.STDOUT).returncode
        finally:
            if edit:
                edit[0].write_bytes(edit[1])
        wall = time.monotonic() - start
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        line = {
            "scenario": s.name,
            "tool": s.tool,
            "cache": s.cache,
            "cmd": s.cmd,
            "cwd": s.cwd,
            "commit": commit,
            "dirty": dirty,
            "run": i,
            "wall_s": round(wall, 2),
            "user_s": round(after.ru_utime - before.ru_utime, 2),
            "sys_s": round(after.ru_stime - before.ru_stime, 2),
            "exit": code,
            "loadavg_before": [round(x, 1) for x in load_before],
            "loadavg_after": [round(x, 1) for x in os.getloadavg()],
            "jobs": JOBS,
            "log": str(log),
            "at": dt.datetime.now().isoformat(timespec="seconds"),
        }
        if code != 0:
            line["tail"] = log.read_text(errors="replace")[-1500:]
        with RESULTS.open("a") as f:
            f.write(json.dumps(line) + "\n")
        print(f"{s.name} run {i}: {wall:.1f}s exit {code} load {load_before[0]:.0f}", flush=True)
    if COLD_DISK_CACHE.exists() and s.cache == "cold" and s.tool == "bazel":
        shutil.rmtree(COLD_DISK_CACHE)


def fresh_cleanup() -> None:
    """Remove the fresh worktree and its Bazel output base (a new one per path)."""
    if FRESH_WT.exists():
        out = subprocess.run([BAZEL, "info", "output_base"], cwd=FRESH_WT, capture_output=True, text=True).stdout.strip()
        subprocess.run([BAZEL, "shutdown"], cwd=FRESH_WT, check=False)
        subprocess.run(["git", "-C", str(REPO), "worktree", "remove", "--force", str(FRESH_WT)], check=False)
        shutil.rmtree(FRESH_WT, ignore_errors=True)
        if out and Path(out).is_dir() and str(STATE) in out:
            subprocess.run(["chmod", "-R", "u+w", out], check=False)
            shutil.rmtree(out, ignore_errors=True)


def main() -> None:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list")
    sub.add_parser("fresh-cleanup")
    r = sub.add_parser("run")
    r.add_argument("patterns", nargs="+")
    r.add_argument("--runs", type=int)
    args = ap.parse_args()
    if args.cmd == "fresh-cleanup":
        fresh_cleanup()
        return
    if args.cmd == "list":
        for s in SCENARIOS:
            print(f"{s.name:22} {s.cache:12} {s.desc}")
        return
    chosen = [s for s in SCENARIOS if any(fnmatch.fnmatch(s.name, p) for p in args.patterns)]
    if not chosen:
        sys.exit("no scenario matches")
    for s in chosen:
        run(s, args.runs or s.runs)


if __name__ == "__main__":
    main()
