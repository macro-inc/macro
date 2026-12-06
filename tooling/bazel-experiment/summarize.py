#!/usr/bin/env python3
"""Summarize results/results.jsonl as markdown tables.

    python3 tooling/bazel-experiment/summarize.py [results.jsonl] > results/SUMMARY.md

One row per (scenario, tool) over the measured runs (warm-up runs are listed
separately). When a scenario has both a `current` and a `bazel` row, a
head-to-head table compares their median wall times (and the `.fixedinput`
variant of the current row, when there is one); PAIRS adds comparisons between
differently named scenarios. When results/kache-runs.jsonl exists
(kache_runs.py), the main table shows kache's median hit rate. Only runs of the
same code as each scenario's latest run count unless --all-commits is given:
commits that differ only under tooling/bazel-experiment/ are the same code, and
for the current tool so are commits that differ only in Bazel's own files.
"""

from __future__ import annotations

import argparse
import json
import re
import statistics
import subprocess
from collections import defaultdict
from functools import cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent


# Runs left out of every table, with the reason. They stay in results.jsonl.
# Keys are (session, scenario) or (session, scenario, tool).
EXCLUDED = {
    ("20261206T045755Z-927061", "env.devshell"): (
        "a harness commit landed between its runs, so runs 2–3 measured the first entry after a new "
        "commit (`nix develop` copies the tree), not an unchanged one; measured again in a later session"
    ),
    **{
        ("20261206T123443Z-b338a1", s, "bazel"): (
            "measured before assemble_local_stack.sh stopped re-linking every binary (a new hard link changes "
            "ctime, so each build re-hashed the whole stack, ~6 s) and stopped cquery from switching to the test "
            "profile; measured again in a later session"
        )
        for s in ("run_local.fresh_instance", "run_local.restart", "run_local.rebuild.leaf")
    },
    **{
        ("20261206T132040Z-6b7d2f", s, "bazel"): (
            "`//...` failed in under a second: a local stack had left a root-owned Caddy data directory under "
            "infra/local/generated, which Bazel could not list; REPO.bazel now ignores that directory"
        )
        for s in (
            "check.clippy",
            "check.clippy.incr.core",
            "build.workspace.noop",
            "test.rust.workspace",
            "test.rust.workspace.rerun",
        )
    },
}


def excluded_why(line: dict) -> str | None:
    return EXCLUDED.get((line["session"], line["scenario"], line["tool"])) or EXCLUDED.get(
        (line["session"], line["scenario"])
    )


# Files only Bazel reads. A change to them is not a change to what the current
# tooling builds, so current-tool runs on either side of one are the same code.
BAZEL_ONLY = [
    ":(exclude,glob)**/BUILD.bazel",
    ":(exclude,glob)**/*.bzl",
    ":(exclude,glob)*.MODULE.bazel",
    ":(exclude)MODULE.bazel",
    ":(exclude)MODULE.bazel.lock",
    ":(exclude)REPO.bazel",
    ":(exclude).bazelrc",
    ":(exclude).bazelversion",
    ":(exclude).bazelignore",
    ":(exclude)bazel",
]

# Comparisons between differently named scenarios: (bazel scenario, current
# scenario, what the pair means).
PAIRS = [
    (
        "test.rust.crates.rerun",
        "test.rust.crates",
        "both run every test: nextest has no result cache, so its warm run is a rerun",
    ),
    (
        "test.web.vitest.shards.incr",
        "test.web.vitest.shards",
        "both run all three shards: Vitest has no result cache, and Bazel's edit invalidates every shard",
    ),
]


@cache
def same_code(a: str, b: str, tool: str) -> bool:
    """True when commits a and b differ only in files that don't change the tool's measurement."""
    if a == b:
        return True
    paths = [".", ":(exclude)tooling/bazel-experiment"] + (BAZEL_ONLY if tool == "current" else [])
    diff = subprocess.run(
        ["git", "-C", str(REPO), "diff", "--quiet", a, b, "--", *paths],
        capture_output=True,
        check=False,
    )
    return diff.returncode == 0


def fmt_s(x: float | None) -> str:
    if x is None:
        return "–"
    if x >= 120:
        return f"{x / 60:.1f} min"
    return f"{x:.1f} s"


def cpu(line: dict) -> float:
    return line.get("user_s", 0) + line.get("sys_s", 0) + line.get("bazel_server_cpu_s", 0)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("results", nargs="?", default=str(HERE / "results" / "results.jsonl"))
    ap.add_argument("--all-commits", action="store_true")
    args = ap.parse_args()

    lines = [json.loads(x) for x in Path(args.results).read_text().splitlines() if x.strip()]
    kache_path = Path(args.results).with_name("kache-runs.jsonl")
    kache = {}
    if kache_path.exists():
        for x in kache_path.read_text().splitlines():
            if x.strip():
                k = json.loads(x)
                kache[(k["session"], k["scenario"], k["tool"], k["run_index"], k["warmup"])] = k
    order = []
    groups: dict[tuple, list] = defaultdict(list)
    excluded = [x for x in lines if excluded_why(x)]
    lines = [x for x in lines if not excluded_why(x)]
    # A run whose setup failed has no measurement.
    unstarted = [x for x in lines if "wall_s" not in x]
    lines = [x for x in lines if "wall_s" in x]
    for line in lines:
        key = (line["scenario"], line["tool"])
        if key not in groups:
            order.append(key)
        groups[key].append(line)

    if not args.all_commits:
        for key, rows in groups.items():
            latest = rows[-1]["commit"]
            groups[key] = [r for r in rows if same_code(r["commit"], latest, key[1])]

    def hit_rate(rows: list) -> str:
        rates = [
            k["hit_rate_pct"]
            for r in rows
            if (k := kache.get((r["session"], r["scenario"], r["tool"], r["run_index"], r["warmup"])))
            and k["hit_rate_pct"] is not None
        ]
        return f"{statistics.median(rates):.0f}%" if rates else "–"

    print("| scenario | tool | cache | n | median wall | min–max wall | median CPU (user+sys) | max RSS | exit | load 1m (before) | kache hits | commit |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    medians: dict[tuple, float] = {}
    # Every scenario's median and its context, failed runs included, for the head-to-head.
    summary: dict[tuple, dict] = {}
    warmups = []
    for key in order:
        rows = groups[key]
        measured = [r for r in rows if not r.get("warmup")]
        warmups += [r for r in rows if r.get("warmup")]
        if not measured:
            continue
        ok = [r for r in measured if r["exit_code"] == 0]
        walls = [r["wall_s"] for r in (ok or measured)]
        med = statistics.median(walls)
        if ok:
            medians[key] = med
        summary[key] = {
            "median": med,
            "ok": bool(ok),
            "n": len(ok) if ok else len(measured),
            "commit": measured[-1]["commit_short"],
            "load": statistics.median(r["loadavg_before"][0] for r in measured),
        }
        exits = sorted({r["exit_code"] for r in measured})
        loads = [r["loadavg_before"][0] for r in measured]
        rss = max(r["max_rss_kb"] for r in measured) / 1024 / 1024
        print(
            f"| {key[0]} | {key[1]} | {measured[0]['cache_state']} "
            f"| {len(measured) if len(ok) in (0, len(measured)) else f'{len(ok)} ok of {len(measured)}'} "
            f"| {fmt_s(med)} | {fmt_s(min(walls))}–{fmt_s(max(walls))} "
            f"| {fmt_s(statistics.median(cpu(r) for r in measured))} | {rss:.1f} GiB "
            f"| {','.join(map(str, exits))}{'' if ok else ' (failed)'} "
            f"| {min(loads):.0f}–{max(loads):.0f} | {hit_rate(measured)} | {measured[0]['commit_short']} |"
        )

    if warmups:
        print("\nWarm-up runs (first run of a scenario, recorded but not in the medians):\n")
        print("| scenario | tool | wall | CPU | exit | load 1m (before) | kache hits |")
        print("|---|---|---|---|---|---|---|")
        for r in warmups:
            print(
                f"| {r['scenario']} | {r['tool']} | {fmt_s(r['wall_s'])} | {fmt_s(cpu(r))} "
                f"| {r['exit_code']} | {r['loadavg_before'][0]:.0f} | {hit_rate([r])} |"
            )

    pairs = [(s, s, "") for s, t in order if t == "current" and (s, "bazel") in summary]
    pairs += [(b, c, why) for b, c, why in PAIRS if (b, "bazel") in summary and (c, "current") in summary]
    if pairs:
        print("\nHead to head (median wall of successful runs; n, commit and median 1-minute load per side):\n")
        print("| scenario | current | current, input fixed | bazel | bazel / current | bazel / fixed |")
        print("|---|---|---|---|---|---|")

        def cell(x: dict | None) -> str:
            if x is None:
                return "–"
            failed = "" if x["ok"] else " **failed**"
            return f"{fmt_s(x['median'])}{failed} <sub>n={x['n']} {x['commit']} load {x['load']:.0f}</sub>"

        def ratio(b: dict, c: dict | None) -> str:
            if c is None:
                return "–"
            both = b["ok"] == c["ok"]
            return f"{b['median'] / c['median']:.2f}×" + ("" if both else " (one side failed)")

        notes = []
        for b_name, c_name, why in pairs:
            b, c = summary[(b_name, "bazel")], summary[(c_name, "current")]
            f = summary.get((c_name + ".fixedinput", "current"))
            label = b_name if b_name == c_name else f"{b_name} (bazel) vs {c_name} (current)¹"
            if why:
                notes.append(f"{label.removesuffix('¹')}: {why}")
            print(f"| {label} | {cell(c)} | {cell(f)} | {cell(b)} | {ratio(b, c)} | {ratio(b, f)} |")
        if notes:
            print("\n¹ " + "\n¹ ".join(notes))

    for tool, other in (("bazel", "current"), ("current", "bazel")):
        paired = {b if tool == "bazel" else c for b, c, _ in pairs}
        alone = [
            s for s, t in order
            if t == tool and (s, tool) in summary and s not in paired
            and not s.endswith(".fixedinput") and not s.startswith("footprint.")
        ]
        if alone:
            print(f"\nScenarios with no {other} counterpart ({tool} only): " + ", ".join(f"`{s}`" for s in alone) + ".")

    latest_sizes = {}
    for r in lines:
        if r.get("sizes"):
            latest_sizes[r["tool"]] = r
    if latest_sizes:
        print("\nDisk footprint (latest record per tool):\n")
        print("| tool | path | on disk | apparent | commit |")
        print("|---|---|---|---|---|")
        for tool, r in latest_sizes.items():
            for label, v in r["sizes"].items():
                if not v.get("exists", True):
                    print(f"| {tool} | {label} | absent | | {r['commit_short']} |")
                else:
                    print(
                        f"| {tool} | {label} | {v['disk_bytes'] / 2**30:.1f} GiB "
                        f"| {v['apparent_bytes'] / 2**30:.1f} GiB | {r['commit_short']} |"
                    )
            collected = r.get("collected") or ""
            if m := re.search(r'"store_bytes":\s*(\d+)', collected):
                print(f"| {tool} | kache store (shared, `kache stats`) | {int(m.group(1)) / 2**30:.1f} GiB | | {r['commit_short']} |")
            if m := re.search(r"output_base apparent=(\d+) disk=(\d+)", collected):
                print(
                    f"| {tool} | this worktree's output base | {int(m.group(2)) / 2**30:.1f} GiB "
                    f"| {int(m.group(1)) / 2**30:.1f} GiB | {r['commit_short']} |"
                )

    if unstarted:
        print("\nRuns that never started (no measurement):\n")
        for x in unstarted:
            print(f"- `{x['scenario']}` ({x['tool']}), session `{x['session']}`, run {x['run_index']}: {x.get('error')}.")

    if excluded:
        print("\nLeft out of the tables (still in results.jsonl):\n")
        for key, why in EXCLUDED.items():
            n = sum(1 for x in excluded if (x["session"], x["scenario"], x["tool"])[: len(key)] == key)
            if n:
                tool = f" ({key[2]})" if len(key) > 2 else ""
                print(f"- `{key[1]}`{tool}, session `{key[0]}`, {n} runs: {why}.")


if __name__ == "__main__":
    main()
