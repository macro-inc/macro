#!/usr/bin/env python3
"""Summarize a `bazel test --keep_going` console log: what built, passed, failed and why.

    tooling/bazel-experiment/test_report.py <console.log> [--json out.json]

Reads the console log (progress lines and all) and each failed test's
bazel-testlogs/<pkg>/<name>/test.log from the current checkout.
"""

import argparse
import collections
import json
import re
from pathlib import Path

ROOT = re.escape(str(Path.cwd().resolve()))
COMPILE = re.compile(rf"^ERROR: {ROOT}/(\S+)/BUILD\.bazel:\d+:\d+: Compiling Rust (?:metadata )?\S+ (\S+) ")
BUILD_SCRIPT = re.compile(rf"^ERROR: {ROOT}/(\S+)/BUILD\.bazel:\d+:\d+: Running Cargo build script")
RESULT = re.compile(r"^(//\S+)\s+(?:\(cached\) )?(PASSED|FAILED TO BUILD|FAILED|NO STATUS|TIMEOUT|FLAKY)")


def compile_reason(lines: list[str], i: int) -> str:
    for line in lines[i + 1 : i + 80]:
        if "SQLX_OFFLINE=true" in line:
            return "sqlx query! with no offline data (test query)"
        if line.startswith("error") and not line.startswith("error: aborting"):
            return line[:120]
        if line.startswith("ERROR:"):
            break
    return "compile error (stderr truncated)"


def runtime_reason(log: str) -> str:
    if "DATABASE_URL must be set" in log or "DATABASE_URL" in log and "NotPresent" in log:
        return "needs DATABASE_URL"
    if re.search(r"unable to connect to redis|REDIS_UR[IL]", log):
        return "needs Redis"
    if "Connection refused" in log:
        return "connection refused (a service it expects)"
    if "snapshot assertion" in log:
        return "insta snapshot mismatch"
    if re.search(r"No such file or directory|NotFound", log):
        return "file not found at run time"
    m = re.search(r"panicked at [^\n]+\n([^\n]+)", log)
    return "panic: " + m.group(1)[:100] if m else "other"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("log", type=Path)
    ap.add_argument("--json", type=Path)
    args = ap.parse_args()
    lines = args.log.read_text(errors="replace").replace("\r", "\n").splitlines()

    status = {}
    compile_fail = {}
    for i, line in enumerate(lines):
        if m := COMPILE.match(line):
            compile_fail[f"//{m.group(1)}:{m.group(2)}"] = compile_reason(lines, i)
        elif m := BUILD_SCRIPT.match(line):
            compile_fail[f"//{m.group(1)}:build_script"] = "build script failed"
        elif m := RESULT.match(line):
            status[m.group(1)] = m.group(2)

    reasons = {}
    for target, st in status.items():
        if st in ("FAILED", "TIMEOUT"):
            pkg, name = target[2:].split(":")
            log = Path("bazel-testlogs", pkg, name, "test.log")
            reasons[target] = "timeout" if st == "TIMEOUT" else runtime_reason(
                log.read_text(errors="replace") if log.exists() else ""
            )
        elif st == "FAILED TO BUILD":
            reasons[target] = compile_fail.get(target, "a dependency failed to build")

    counts = collections.Counter(status.values())
    print("tests:", dict(counts), "| compile failures:", len(compile_fail))
    for line in lines:
        if line.startswith(("Executed ", "INFO: Elapsed", "real\t")):
            print(line)
    print("\ncompile failures by reason:")
    for reason, n in collections.Counter(compile_fail.values()).most_common():
        print(f"  {n:4} {reason}")
    print("\nfailed tests by reason:")
    by_reason = collections.defaultdict(list)
    for target, reason in reasons.items():
        if status[target] != "FAILED TO BUILD":
            by_reason[reason].append(target)
    for reason, targets in sorted(by_reason.items(), key=lambda kv: -len(kv[1])):
        print(f"  {len(targets):4} {reason}")
        for t in sorted(targets)[:8]:
            print(f"         {t}")
    if args.json:
        args.json.write_text(json.dumps(
            {"status": status, "compile_failures": compile_fail, "reasons": reasons}, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
