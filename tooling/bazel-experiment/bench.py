#!/usr/bin/env python3
"""Benchmark harness for the Bazel experiment: run a scenario N times, append JSON lines.

Run through ./bench (which enters `nix develop` so "current" scenarios see the
exact developer shell, kache included):

    tooling/bazel-experiment/bench list
    tooling/bazel-experiment/bench run build.stack.noop check.rust
    tooling/bazel-experiment/bench run 'build.*' --runs 1
    tooling/bazel-experiment/bench run all          # every scenario, canonical order
    tooling/bazel-experiment/bench run @current     # every scenario of one tool

Each measured run adds one line to results/results.jsonl: scenario, tool,
exact command, commit, wall/user/sys seconds, max RSS, exit code, loadavg and
CPU pressure before/after, job cap, cache state, timestamp. A run's full output
goes to the log dir (not checked in); a failed run keeps its last lines in the
JSON line.

The lines wait in the state dir until `bench run` ends and are appended to the
results file then. The results file is tracked, and changing it mid-run would
make every `nix develop` after it (run_local's included) copy the tree first.

user/sys/max RSS come from wait4() on the measured shell: the CPU of every
descendant it reaped, and the RSS of the largest single process. A Bazel build
runs in a server process the client does not reap, so for tool=bazel the
harness also adds the CPU every process under the Bazel output root used during
the run (`bazel_server_cpu_s`); persistent workers still alive afterwards are
not counted.
"""

from __future__ import annotations

import argparse
import datetime as dt
import fnmatch
import hashlib
import json
import os
import platform
import resource
import shutil
import signal
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from scenarios import SCENARIOS, Scenario  # noqa: E402
from stack import cargo_build_args  # noqa: E402

REPO = HERE.parents[1]
RESULTS = HERE / "results" / "results.jsonl"
STATE = Path(os.environ.get("BENCH_STATE_DIR", Path.home() / ".local/state/bazel-experiment"))
LOGS = STATE / "bench-logs"
SCRATCH = STATE / "scratch"
PENDING = STATE / "bench-pending-edits.json"
CLK_TCK = os.sysconf("SC_CLK_TCK")


# --------------------------------------------------------------------------- env


def sh(cmd: str, cwd: Path = REPO) -> str:
    return subprocess.run(
        ["bash", "-c", cmd], cwd=cwd, capture_output=True, text=True, check=False
    ).stdout.strip()


def loadavg() -> list[float]:
    return [float(x) for x in Path("/proc/loadavg").read_text().split()[:3]]


def cpu_pressure() -> float | None:
    """`some avg10` from PSI: share of the last 10 s some task waited for a CPU."""
    try:
        line = Path("/proc/pressure/cpu").read_text().splitlines()[0]
        return float(line.split()[1].split("=")[1])
    except (OSError, IndexError, ValueError):
        return None


def commit_info() -> dict:
    # Tracked changes only: they are what makes `nix develop` copy the tree.
    dirty = sh("git status --porcelain --untracked-files=no")
    return {
        "commit": sh("git rev-parse HEAD"),
        "commit_short": sh("git rev-parse --short=11 HEAD"),
        "dirty": bool(dirty),
    }


def machine_info() -> dict:
    mem_kb = 0
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemTotal:"):
            mem_kb = int(line.split()[1])
    return {
        "cpus": os.cpu_count(),
        "mem_gib": round(mem_kb / 1024 / 1024),
        "kernel": platform.release(),
    }


def tool_versions(tool: str) -> dict:
    if tool == "bazel":
        bazel = os.environ.get("BAZEL", str(HERE / "bazel"))
        return {"bazel": sh(f"{bazel} --version 2>/dev/null | head -1")}
    return {
        "rustc": sh("rustc --version"),
        "cargo": sh("cargo --version"),
        "bun": sh("bun --version"),
        "kache": sh("kache --version 2>/dev/null"),
        "rustc_wrapper": Path(os.environ.get("RUSTC_WRAPPER", "")).name or None,
    }


# ------------------------------------------------------------------ bazel cpu


def bazel_tree_cpu(root: str) -> dict[int, float]:
    """CPU seconds (self + reaped children) per live process under a Bazel output root."""
    out = {}
    for p in Path("/proc").iterdir():
        if not p.name.isdigit():
            continue
        try:
            if root.encode() not in (p / "cmdline").read_bytes():
                continue
            stat = (p / "stat").read_text()
        except OSError:
            continue
        fields = stat[stat.rindex(")") + 2 :].split()
        # utime stime cutime cstime are fields 14-17 (1-based), i.e. 11..14 here.
        ticks = sum(int(x) for x in fields[11:15])
        out[int(p.name)] = ticks / CLK_TCK
    return out


# ----------------------------------------------------------------------- edits


class Edit:
    """Append a unique, real code change to a file; restore its bytes afterwards."""

    TEMPLATES = {
        "rust": "\n/// Benchmark edit (tooling/bazel-experiment), reverted after the run.\n"
        '#[expect(dead_code, reason = "benchmark edit")]\n'
        "const BENCH_EDIT_{n}: u64 = {n};\n",
        "ts": "\nexport const BENCH_EDIT_{n} = {n};\n",
    }

    def __init__(self, path: str, kind: str, root: Path):
        self.path = root / path
        self.kind = kind
        self.original: bytes | None = None

    def apply(self) -> int:
        n = int(time.time() * 1000) % 10**12
        self.original = self.path.read_bytes()
        pending = json.loads(PENDING.read_text()) if PENDING.exists() else {}
        pending[str(self.path)] = self.original.decode()
        PENDING.write_text(json.dumps(pending))
        with self.path.open("ab") as f:
            f.write(self.TEMPLATES[self.kind].format(n=n).encode())
        return n

    def revert(self) -> None:
        if self.original is None:
            return
        self.path.write_bytes(self.original)
        self.original = None
        pending = json.loads(PENDING.read_text()) if PENDING.exists() else {}
        pending.pop(str(self.path), None)
        PENDING.write_text(json.dumps(pending))


class Patch:
    """Replace one exact snippet in a file for a whole scenario; restore its bytes afterwards.

    Shares the pending-edits store with Edit, so an interrupted run restores it too.
    """

    def __init__(self, path: str, old: str, new: str, root: Path):
        self.path = root / path
        self.old = old
        self.new = new
        self.original: bytes | None = None

    def apply(self) -> None:
        text = self.path.read_text()
        if text.count(self.old) != 1:
            raise SystemExit(f"patch for {self.path} expects exactly one {self.old!r}; found {text.count(self.old)}")
        self.original = text.encode()
        pending = json.loads(PENDING.read_text()) if PENDING.exists() else {}
        pending.setdefault(str(self.path), text)
        PENDING.write_text(json.dumps(pending))
        self.path.write_text(text.replace(self.old, self.new))

    revert = Edit.revert


def restore_pending_edits() -> None:
    if not PENDING.exists():
        return
    for path, text in json.loads(PENDING.read_text()).items():
        print(f"restoring {path} from an interrupted run", file=sys.stderr)
        Path(path).write_text(text)
    PENDING.unlink()


# ------------------------------------------------------------------- running


def expand(text: str | None, ctx: dict) -> str | None:
    if text is None:
        return None
    for key, value in ctx.items():
        text = text.replace(f"@{key}@", str(value))
    return text


def build_env(sc: Scenario, ctx: dict) -> dict:
    env = dict(os.environ)
    env["CARGO_BUILD_JOBS"] = str(ctx["JOBS"])
    env["CARGO_TERM_COLOR"] = "never"
    env["NO_COLOR"] = "1"
    for key, value in sc.env.items():
        if value is None:
            env.pop(key, None)
        else:
            env[key] = expand(value, ctx)
    return env


def run_step(label: str, cmd: str | None, cwd: Path, env: dict, log) -> int:
    """An unmeasured step (prepare/setup/teardown); output goes to the run log."""
    if not cmd:
        return 0
    log.write(f"\n### {label}: {cmd}\n".encode())
    log.flush()
    return subprocess.run(
        ["bash", "-c", cmd], cwd=cwd, env=env, stdout=log, stderr=subprocess.STDOUT, check=False
    ).returncode


def measure(cmd: str, cwd: Path, env: dict, log, timeout: int) -> dict:
    log.write(f"\n### measured: {cmd}\n".encode())
    log.flush()
    start = time.monotonic()
    proc = subprocess.Popen(
        ["bash", "-c", cmd],
        cwd=cwd,
        env=env,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    timed_out = threading.Event()

    def kill():
        timed_out.set()
        # Only the session this run created: the measured shell and its children.
        os.killpg(proc.pid, signal.SIGTERM)

    timer = threading.Timer(timeout, kill)
    timer.start()
    _, status, ru = os.wait4(proc.pid, 0)
    timer.cancel()
    wall = time.monotonic() - start
    proc.returncode = os.waitstatus_to_exitcode(status)
    return {
        "wall_s": round(wall, 3),
        "user_s": round(ru.ru_utime, 3),
        "sys_s": round(ru.ru_stime, 3),
        "max_rss_kb": ru.ru_maxrss,
        "exit_code": proc.returncode,
        "timed_out": timed_out.is_set(),
    }


def tail(path: Path, lines: int = 40) -> list[str]:
    data = path.read_bytes()[-20000:].decode(errors="replace").splitlines()
    return data[-lines:]


def dir_size(path: Path) -> dict:
    if not path.exists():
        return {"exists": False}
    disk = sh(f"du -s --block-size=1 {path} 2>/dev/null | cut -f1")
    apparent = sh(f"du -s --apparent-size --block-size=1 {path} 2>/dev/null | cut -f1")
    return {"disk_bytes": int(disk or 0), "apparent_bytes": int(apparent or 0)}


def run_scenario(sc: Scenario, args, session: str, base_ctx: dict) -> bool:
    ctx = dict(base_ctx)
    cwd = Path(expand(sc.cwd, ctx))
    if not cwd.is_absolute():
        cwd = REPO / cwd
    ctx["CWD"] = cwd
    env = build_env(sc, ctx)
    runs = args.runs if args.runs is not None else sc.runs
    warmup = args.warmup if args.warmup is not None else sc.warmup
    LOGS.mkdir(parents=True, exist_ok=True)
    stamp = dt.datetime.now().strftime("%Y%m%dT%H%M%S")
    log_path = LOGS / f"{stamp}-{sc.name}.log"
    ctx["LOG"] = log_path
    meta = commit_info()
    versions = tool_versions(sc.tool)
    machine = machine_info()
    cmd = expand(sc.cmd, ctx)
    print(f"== {sc.name} [{sc.tool}, {sc.cache}] runs={runs} warmup={warmup} log={log_path}")
    if args.dry_run:
        for label, text in (("prepare", sc.prepare), ("setup", sc.setup), ("measured", sc.cmd),
                            ("teardown", sc.teardown), ("finish", sc.finish)):
            if text:
                print(f"   {label}: {expand(text, ctx)}")
        for path, _, _ in sc.patches:
            print(f"   patched: {path}")
        return True
    patches = [Patch(p, old, new, REPO) for p, old, new in sc.patches]
    try:
        for patch in patches:
            patch.apply()
        ok = run_runs(sc, args, session, ctx, cwd, env, runs, warmup, log_path, meta, versions, machine, cmd)
    finally:
        for patch in patches:
            patch.revert()
    return ok


def run_runs(sc, args, session, ctx, cwd, env, runs, warmup, log_path, meta, versions, machine, cmd) -> bool:
    ok = True
    with log_path.open("ab") as log:
        if run_step("prepare", expand(sc.prepare, ctx), REPO, env, log) != 0:
            print(f"   prepare failed; see {log_path}")
            record(sc, args, session, ctx, cmd, meta, versions, machine, None, log_path,
                   {"exit_code": -1, "error": "prepare failed"}, warm=False)
            return False
        try:
            total = warmup + runs
            for i in range(total):
                is_warmup = i < warmup
                if run_step("setup", expand(sc.setup, ctx), REPO, env, log) != 0:
                    print(f"   setup failed on run {i}; see {log_path}")
                    record(sc, args, session, ctx, cmd, meta, versions, machine, i, log_path,
                           {"exit_code": -1, "error": "setup failed"}, warm=is_warmup)
                    ok = False
                    break
                edits = [Edit(p, k, cwd) for p, k in sc.edits]
                edit_ns = [e.apply() for e in edits]
                la_before, psi_before = loadavg(), cpu_pressure()
                bz_root = expand(sc.bazel_root, ctx) or ctx["BAZEL_ROOT"]
                bz_before = bazel_tree_cpu(bz_root) if sc.tool == "bazel" else {}
                started = dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")
                try:
                    res = measure(cmd, cwd, env, log, sc.timeout)
                finally:
                    for e in edits:
                        e.revert()
                res["loadavg_before"] = la_before
                res["loadavg_after"] = loadavg()
                res["cpu_psi_avg10_before"] = psi_before
                res["cpu_psi_avg10_after"] = cpu_pressure()
                res["started_at"] = started
                if sc.tool == "bazel":
                    after = bazel_tree_cpu(bz_root)
                    res["bazel_server_cpu_s"] = round(
                        sum(v - bz_before.get(pid, 0.0) for pid, v in after.items()), 3
                    )
                if edit_ns:
                    res["edit_markers"] = edit_ns
                if sc.patches:
                    res["patched"] = [p for p, _, _ in sc.patches]
                if sc.sizes:
                    res["sizes"] = {
                        label: dir_size(Path(expand(p, ctx)).expanduser())
                        for label, p in sc.sizes.items()
                    }
                if sc.collect:
                    res["collected"] = sh(expand(sc.collect, ctx), cwd)
                if res["exit_code"] != 0:
                    res["tail"] = tail(log_path)
                record(sc, args, session, ctx, cmd, meta, versions, machine, i, log_path, res,
                       warm=is_warmup)
                tag = "warmup" if is_warmup else f"run {i - warmup + 1}/{runs}"
                print(
                    f"   {tag}: wall={res['wall_s']:.1f}s user={res['user_s']:.0f}s "
                    f"sys={res['sys_s']:.0f}s rss={res['max_rss_kb'] // 1024}MiB "
                    f"exit={res['exit_code']} load={la_before[0]:.0f}->{res['loadavg_after'][0]:.0f}"
                )
                td = run_step("teardown", expand(sc.teardown, ctx), REPO, env, log)
                if res["exit_code"] != 0:
                    ok = False
                    if sc.stop_on_fail:
                        print(f"   stopping {sc.name} after a failed run; see {log_path}")
                        break
                if td != 0:
                    print(f"   teardown failed (exit {td}); see {log_path}")
        finally:
            run_step("finish", expand(sc.finish, ctx), REPO, env, log)
    return ok


def scrub(text: str) -> str:
    """Keep machine paths, the account name in them, and the host name out of the checked-in results."""
    text = text.replace(str(REPO), ".").replace(str(Path.home()), "~")
    return text.replace(os.uname().nodename, "host")


def staged_results(results: Path) -> Path:
    """Where a run's lines wait for the end of `bench run`: outside the tracked tree."""
    key = hashlib.sha1(str(results.resolve()).encode()).hexdigest()[:8]
    return STATE / f"results-staged-{key}.jsonl"


def flush_results(results: Path) -> None:
    """Append the staged lines (also any a crashed run left) to the results file."""
    staged = staged_results(results)
    if not staged.exists():
        return
    results.parent.mkdir(parents=True, exist_ok=True)
    with results.open("a") as f:
        f.write(staged.read_text())
    staged.unlink()
    print(f"results appended to {results}")


def record(sc, args, session, ctx, cmd, meta, versions, machine, index, log_path, res, warm):
    line = {
        "scenario": sc.name,
        "tool": sc.tool,
        "cache_state": "first" if warm else sc.cache,
        "warmup": warm,
        "run_index": index,
        "runs_planned": args.runs if args.runs is not None else sc.runs,
        "command": cmd,
        "cwd": str(ctx["CWD"]),
        "description": sc.desc,
        "jobs": ctx["JOBS"],
        "session": session,
        **meta,
        **res,
        "versions": versions,
        "machine": machine,
        "log": log_path.name,
        "recorded_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
    }
    if args.note:
        line["note"] = args.note
    out = staged_results(Path(args.results))
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a") as f:
        # Scrub the whole line: collected output and log tails carry paths too.
        f.write(scrub(json.dumps(line, sort_keys=False)) + "\n")


def select(patterns: list[str]) -> list[Scenario]:
    """`all`, `@tool` / `@group`, a name glob (both tools), or `tool:glob`."""
    if patterns == ["all"]:
        return list(SCENARIOS)
    picked = []
    for pat in patterns:
        if pat.startswith("@"):
            group = pat[1:]
            hits = [s for s in SCENARIOS if s.tool == group or group in s.groups]
        elif ":" in pat:
            tool, glob = pat.split(":", 1)
            hits = [s for s in SCENARIOS if s.tool == tool and fnmatch.fnmatchcase(s.name, glob)]
        else:
            hits = [s for s in SCENARIOS if fnmatch.fnmatchcase(s.name, pat)]
        if not hits:
            raise SystemExit(f"no scenario matches {pat!r} (see `bench list`)")
        picked += [s for s in hits if s not in picked]
    return picked


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list")
    run = sub.add_parser("run")
    run.add_argument("patterns", nargs="+", help="scenario names/globs, @tool, @group, or all")
    run.add_argument("--runs", type=int, help="override the scenario's run count")
    run.add_argument("--warmup", type=int, help="override the scenario's warm-up run count")
    run.add_argument("--jobs", type=int, default=int(os.environ.get("BENCH_JOBS", "32")))
    run.add_argument("--results", default=str(RESULTS))
    run.add_argument("--note", help="free text stored on every line of this invocation")
    run.add_argument("--dry-run", action="store_true")
    run.add_argument("--keep-going", action="store_true", help="continue after a failed scenario")
    args = ap.parse_args()
    # No core dumps from anything this runs: an aborted Vitest run otherwise
    # writes ~9 GB of cores into apps/web, inside the measured time.
    resource.setrlimit(resource.RLIMIT_CORE, (0, resource.getrlimit(resource.RLIMIT_CORE)[1]))

    if args.cmd == "list":
        for s in SCENARIOS:
            print(f"{s.tool + ':' + s.name:44s} {s.tool:8s} {s.cache:12s} runs={s.runs}+{s.warmup}w  {s.desc}")
        return

    picked = select(args.patterns)
    if any(s.tool == "current" for s in picked) and not os.environ.get("IN_NIX_SHELL") and not args.dry_run:
        raise SystemExit("current-tool scenarios must run inside `nix develop`: use tooling/bazel-experiment/bench")
    restore_pending_edits()
    SCRATCH.mkdir(parents=True, exist_ok=True)
    session = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ") + "-" + uuid.uuid4().hex[:6]
    ctx = {
        "JOBS": args.jobs,
        "REPO": REPO,
        "STATE": STATE,
        "COMMIT": sh("git rev-parse HEAD"),
        "SCRATCH": SCRATCH,
        "STACK_ARGS": " ".join(cargo_build_args()),
        "BAZEL_ROOT": os.environ.get("BAZEL_OUTPUT_USER_ROOT", str(STATE / "root")),
        "BAZEL": os.environ.get("BAZEL", str(HERE / "bazel")),
    }
    if not args.dry_run and commit_info()["dirty"]:
        print("warning: tracked files are changed, so every `nix develop` in this run copies the tree first; "
              "commit them (results included) for clean numbers")
    failed = []
    try:
        for sc in picked:
            if not run_scenario(sc, args, session, ctx):
                failed.append(sc.name)
                if not args.keep_going and not args.dry_run:
                    break
    finally:
        flush_results(Path(args.results))
    if failed:
        print(f"failed: {', '.join(failed)}")
        sys.exit(1)


if __name__ == "__main__":
    if shutil.which("bash") is None:
        raise SystemExit("bash is required")
    main()
