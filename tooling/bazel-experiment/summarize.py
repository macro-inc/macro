#!/usr/bin/env python3
"""Summarize results/results.jsonl as markdown tables.

    python3 tooling/bazel-experiment/summarize.py [results.jsonl] > results/SUMMARY.md

One row per (scenario, tool) over the measured runs (warm-up runs are listed
separately). When a scenario has both a `current` and a `bazel` row, a
head-to-head table compares their median wall times. Only the latest commit's
runs of each scenario count unless --all-commits is given.
"""

from __future__ import annotations

import argparse
import json
import statistics
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent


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
    order = []
    groups: dict[tuple, list] = defaultdict(list)
    for line in lines:
        key = (line["scenario"], line["tool"])
        if key not in groups:
            order.append(key)
        groups[key].append(line)

    if not args.all_commits:
        for key, rows in groups.items():
            latest = rows[-1]["commit"]
            groups[key] = [r for r in rows if r["commit"] == latest]

    print("| scenario | tool | cache | n | median wall | min–max wall | median CPU (user+sys) | max RSS | exit | load 1m (before) | commit |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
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
            f"| {key[0]} | {key[1]} | {measured[0]['cache_state']} | {len(measured)} "
            f"| {fmt_s(med)} | {fmt_s(min(walls))}–{fmt_s(max(walls))} "
            f"| {fmt_s(statistics.median(cpu(r) for r in measured))} | {rss:.1f} GiB "
            f"| {','.join(map(str, exits))}{'' if ok else ' (failed)'} "
            f"| {min(loads):.0f}–{max(loads):.0f} | {measured[0]['commit_short']} |"
        )

    if warmups:
        print("\nWarm-up runs (first run of a scenario, recorded but not in the medians):\n")
        print("| scenario | tool | wall | CPU | exit | load 1m (before) |")
        print("|---|---|---|---|---|---|")
        for r in warmups:
            print(
                f"| {r['scenario']} | {r['tool']} | {fmt_s(r['wall_s'])} | {fmt_s(cpu(r))} "
                f"| {r['exit_code']} | {r['loadavg_before'][0]:.0f} |"
            )

    pairs = [s for s, t in order if t == "current" and (s, "bazel") in medians and (s, "current") in medians]
    if pairs:
        print("\nHead to head (median wall, successful runs only):\n")
        print("| scenario | current | bazel | bazel / current |")
        print("|---|---|---|---|")
        for s in pairs:
            c, b = medians[(s, "current")], medians[(s, "bazel")]
            print(f"| {s} | {fmt_s(c)} | {fmt_s(b)} | {b / c:.2f}× |")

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


if __name__ == "__main__":
    main()
