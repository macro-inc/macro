#!/usr/bin/env python3
"""Make bazel/rust/cargo-bazel-lock.json portable after a crate_universe repin.

crate_universe records each `[patch]` path crate (vendor/*) by the absolute
path of the checkout that repinned. This rewrites those paths relative to the
workspace (bazel/rust/rules_rust_relative_paths.patch resolves them again) and
then refreshes the lockfile's checksum, which covers its contents: Bazel's
digest check names the expected value, and this writes it in.

  CARGO_BAZEL_REPIN=1 tooling/bazel-experiment/bazel query @crates//:all >/dev/null
  python3 bazel/rust/portable_lock.py

Exits non-zero if the lockfile still fails Bazel's check afterwards.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LOCK = REPO / "bazel/rust/cargo-bazel-lock.json"
BAZEL = os.environ.get("BAZEL", str(REPO / "tooling/bazel-experiment/bazel"))
PROBE = ["query", "--noshow_progress", "@crates//:all"]
EXPECTED = re.compile(r'Expected Digest\("([0-9a-f]{64})"\)')
CHECKSUM = re.compile(r'^(  "checksum": ")([0-9a-f]{64})(",)$', re.M)


def probe() -> subprocess.CompletedProcess[str]:
    env = {k: v for k, v in os.environ.items() if k not in ("CARGO_BAZEL_REPIN", "REPIN")}
    return subprocess.run([BAZEL, *PROBE], cwd=REPO, env=env, text=True, capture_output=True)


def main() -> int:
    text = LOCK.read_text()
    relative = text.replace(f'"{REPO}/', '"')
    # Any other absolute path (another checkout, the home directory, /tmp)
    # would still make the lock machine-specific: checked before writing, so a
    # rejected lock is left as the repin wrote it.
    leftover = [line.strip() for line in relative.splitlines()
                if str(Path.home()) in line or re.search(r'"/[^"]*"', line)]
    if leftover:
        print("portable_lock: machine-specific paths remain:", *leftover[:5], sep="\n  ", file=sys.stderr)
        return 1
    if relative == text:
        print("portable_lock: no absolute paths", file=sys.stderr)
    else:
        LOCK.write_text(relative)
    result = probe()
    if result.returncode == 0:
        return 0
    expected = EXPECTED.search(result.stderr)
    if not expected:
        sys.stderr.write(result.stderr)
        return 1
    text, n = CHECKSUM.subn(rf"\g<1>{expected.group(1)}\g<3>", LOCK.read_text(), count=1)
    if n != 1:
        raise SystemExit("portable_lock: no checksum line in the lockfile")
    LOCK.write_text(text)
    result = probe()
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
    return result.returncode


if __name__ == "__main__":
    sys.exit(main())
