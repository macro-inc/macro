#!/usr/bin/env python3
"""Summarize results/results.jsonl as markdown tables.

    python3 tooling/bazel-experiment/summarize.py [results.jsonl] > results/SUMMARY.md

One row per (scenario, tool) over the measured runs (warm-up runs are listed
separately). When a scenario has both a `current` and a `bazel` row, a
head-to-head table compares their median wall times (and the `.fixedinput`
variant of the current row, when there is one). When results/kache-runs.jsonl
exists (kache_runs.py), the main table shows kache's median hit rate. Only runs
of the same code as each scenario's latest run count (commits that differ only
under tooling/bazel-experiment/ are the same code) unless --all-commits is given.
"""

from __future__ import annotations

import argparse
import json
import statistics
import subprocess
from collections import defaultdict
from functools import cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent


# Runs left out of every table, with the reason. They stay in results.jsonl.
EXCLUDED = {
    ("20261206T045755Z-927061", "env.devshell"): (
        "a harness commit landed between its runs, so runs 2–3 measured the first entry after a new "
        "commit (`nix develop` copies the tree), not an unchanged one; measured again in a later session"
    ),
}


@cache
def same_code(a: str, b: str) -> bool:
    """True when commits a and b differ only in the benchmark tooling."""
    if a == b:
        return True
    diff = subprocess.run(
        ["git", "-C", str(REPO), "diff", "--quiet", a, b, "--", ".", ":(exclude)tooling/bazel-experiment"],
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
    excluded = [x for x in lines if (x["session"], x["scenario"]) in EXCLUDED]
    lines = [x for x in lines if (x["session"], x["scenario"]) not in EXCLUDED]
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
            groups[key] = [r for r in rows if same_code(r["commit"], latest)]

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

    pairs = [s for s, t in order if t == "current" and (s, "bazel") in medians and (s, "current") in medians]
    if pairs:
        print("\nHead to head (median wall, successful runs only):\n")
        print("| scenario | current | current, input fixed | bazel | bazel / current | bazel / fixed |")
        print("|---|---|---|---|---|---|")
        for s in pairs:
            c, b = medians[(s, "current")], medians[(s, "bazel")]
            f = medians.get((s + ".fixedinput", "current"))
            print(
                f"| {s} | {fmt_s(c)} | {fmt_s(f)} | {fmt_s(b)} | {b / c:.2f}× "
                f"| {f'{b / f:.2f}×' if f else '–'} |"
            )

    sizes = [r for r in lines if r.get("sizes")]
    if sizes:
        print("\nDisk footprint (latest):\n")
        print("| path | on disk | apparent |")
        print("|---|---|---|")
        for label, v in sizes[-1]["sizes"].items():
            if not v.get("exists", True):
                print(f"| {label} | absent | |")
            else:
                print(f"| {label} | {v['disk_bytes'] / 2**30:.1f} GiB | {v['apparent_bytes'] / 2**30:.1f} GiB |")

    if unstarted:
        print("\nRuns that never started (no measurement):\n")
        for x in unstarted:
            print(f"- `{x['scenario']}` ({x['tool']}), session `{x['session']}`, run {x['run_index']}: {x.get('error')}.")

    if excluded:
        print("\nLeft out of the tables (still in results.jsonl):\n")
        for (session, scenario), why in EXCLUDED.items():
            n = sum(1 for x in excluded if (x["session"], x["scenario"]) == (session, scenario))
            if n:
                print(f"- `{scenario}`, session `{session}`, {n} runs: {why}.")


if __name__ == "__main__":
    main()
