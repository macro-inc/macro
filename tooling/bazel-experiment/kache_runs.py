#!/usr/bin/env python3
"""Per-run kache numbers for the benchmark records, from kache's own event log.

    nix develop --command python3 tooling/bazel-experiment/kache_runs.py \
        > tooling/bazel-experiment/results/kache-runs.jsonl

kache records one event per rustc invocation it wraps. This reads them with
`kache stats --full --format json --since <window> --root <root>` for the
benchmark worktree and the fresh worktree, and buckets them into each
`current` record's [started_at, started_at + wall_s] window: hits, misses,
skips, and the time spent hashing, looking up, restoring and storing. One JSON
line per record that saw any kache event, with its three slowest units.

Records are matched by (session, scenario, tool, run_index, warmup). Only the
measured command's window counts, so a scenario's setup build is not in it.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
STATE = Path(os.environ.get("BENCH_STATE_DIR", Path.home() / ".local/state/bazel-experiment"))
ROOTS = [REPO, STATE / "scratch" / "fresh-wt"]

SUM_FIELDS = ["key_ms", "lookup_ms", "restore_ms", "store_ms", "wait_ms"]


def kache_events(root: Path, since_hours: int) -> list[dict]:
    out = subprocess.run(
        ["kache", "stats", "--since", f"{since_hours}h", "--root", str(root), "--full", "--format", "json"],
        capture_output=True,
        text=True,
        check=False,
    )
    if out.returncode != 0 or not out.stdout.strip():
        print(f"kache stats for {root}: exit {out.returncode}: {out.stderr.strip()[:300]}", file=sys.stderr)
        return []
    data = json.loads(out.stdout)
    report = data.get("report", data)  # --format json prints the report bare
    return report.get("all_events", [])


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("results", nargs="?", default=str(HERE / "results" / "results.jsonl"))
    ap.add_argument("--root", action="append", type=Path, help="kache root(s); default: this worktree and the fresh one")
    args = ap.parse_args()

    records = [json.loads(x) for x in Path(args.results).read_text().splitlines() if x.strip()]
    records = [r for r in records if r["tool"] == "current" and "started_at" in r]  # not setup failures
    if not records:
        return
    starts = [datetime.fromisoformat(r["started_at"]) for r in records]
    since_hours = int((datetime.now(timezone.utc) - min(starts)).total_seconds() // 3600) + 1

    events = []
    for root in args.root or ROOTS:
        events += kache_events(root, since_hours)
    events.sort(key=lambda e: e["start_unix_ms"])

    for r, start in zip(records, starts):
        lo = start.timestamp() * 1000
        hi = lo + r["wall_s"] * 1000
        window = [e for e in events if lo <= e["start_unix_ms"] <= hi]
        if not window:
            continue
        results = Counter(e.get("result", "?") for e in window)
        cacheable = sum(n for k, n in results.items() if k in ("local_hit", "remote_hit", "prefetch_hit", "miss"))
        hits = sum(n for k, n in results.items() if k.endswith("hit"))
        line = {
            "session": r["session"],
            "scenario": r["scenario"],
            "tool": r["tool"],
            "run_index": r["run_index"],
            "warmup": r["warmup"],
            "events": len(window),
            "results": dict(results),
            "hit_rate_pct": round(100 * hits / cacheable, 1) if cacheable else None,
            "miss_compile_time_s": round(
                sum(e.get("compile_time_ms", 0) for e in window if e.get("result") == "miss") / 1000, 1
            ),
            "elapsed_s": round(sum(e.get("elapsed_ms", 0) for e in window) / 1000, 1),
        }
        for f in SUM_FIELDS:
            line[f.replace("_ms", "_s")] = round(sum(e.get(f, 0) or 0 for e in window) / 1000, 1)
        line["slowest"] = [
            {
                "unit": f"{e.get('package') or e.get('crate_name')}:{e.get('crate_name')}",
                "result": e.get("result"),
                "elapsed_s": round(e.get("elapsed_ms", 0) / 1000, 1),
            }
            for e in sorted(window, key=lambda e: -e.get("elapsed_ms", 0))[:3]
        ]
        print(json.dumps(line))


if __name__ == "__main__":
    main()
