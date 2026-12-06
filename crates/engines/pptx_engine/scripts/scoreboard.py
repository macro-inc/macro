#!/usr/bin/env python3
"""Append one row for a fidelity run to a Markdown scoreboard.

Usage:
    python3 crates/engines/pptx_engine/scripts/scoreboard.py SCOREBOARD.md \
        --scores REPORT_DIR/scores.json --score-exit N \
        --roundtrip-log ROUNDTRIP.log --roundtrip-exit N

Reads the per-slide SSIM from `pptx_corpus score --out`'s scores.json and the
summary line (`N decks, M failed`) of `pptx_corpus roundtrip`, and appends a
row: date, commit, slides scored, mean and median SSIM, slides below 0.7 and
0.8, the score result, and the round-trip result. Writes the table header when
the file is new. Prints the row.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import statistics
import subprocess
import sys
from pathlib import Path

HEADER = (
    "| date (UTC) | commit | scored | mean SSIM | median SSIM | < 0.7 | < 0.8 | score | roundtrip |\n"
    "| --- | --- | --- | --- | --- | --- | --- | --- | --- |\n"
)


def commit() -> str:
    sha = subprocess.run(
        ["git", "rev-parse", "--short=11", "HEAD"], capture_output=True, text=True, check=True
    ).stdout.strip()
    dirty = subprocess.run(
        ["git", "status", "--porcelain", "--untracked-files=no"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    return f"{sha}-dirty" if dirty else sha


def roundtrip_summary(log: Path, exit_code: int) -> str:
    text = log.read_text() if log.is_file() else ""
    found = re.findall(r"^(\d+) decks, (\d+) failed$", text, re.MULTILINE)
    if not found:
        return f"no summary (exit {exit_code})"
    decks, failed = (int(x) for x in found[-1])
    return f"{decks - failed}/{decks} pass" + ("" if exit_code == 0 else f" (exit {exit_code})")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("scoreboard")
    ap.add_argument("--scores", required=True, help="scores.json from `pptx_corpus score --out`")
    ap.add_argument("--score-exit", type=int, required=True)
    ap.add_argument("--roundtrip-log", required=True)
    ap.add_argument("--roundtrip-exit", type=int, required=True)
    args = ap.parse_args(argv)

    scores_path = Path(args.scores)
    rows = json.loads(scores_path.read_text()) if scores_path.is_file() else []
    ssim = [r["ssim"] for r in rows if r.get("ssim") is not None]
    if ssim:
        stats = (
            f"{len(ssim)}/{len(rows)}",
            f"{statistics.mean(ssim):.4f}",
            f"{statistics.median(ssim):.4f}",
            str(sum(s < 0.7 for s in ssim)),
            str(sum(s < 0.8 for s in ssim)),
        )
    else:
        stats = (f"0/{len(rows)}", "-", "-", "-", "-")
    score = "pass" if args.score_exit == 0 else f"fail (exit {args.score_exit})"
    cells = (
        dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d %H:%M"),
        commit(),
        *stats,
        score,
        roundtrip_summary(Path(args.roundtrip_log), args.roundtrip_exit),
    )
    row = "| " + " | ".join(cells) + " |\n"

    board = Path(args.scoreboard)
    board.parent.mkdir(parents=True, exist_ok=True)
    if not board.exists() or board.stat().st_size == 0:
        board.write_text(HEADER)
    with board.open("a") as f:
        f.write(row)
    print(row, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
