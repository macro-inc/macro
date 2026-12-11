"""Run every repository check and fail if any fails.

Each `checks/checks/python/*.py` file is one check, run from the repository
root. Checks in other languages get a sibling folder of `checks/checks/`.
"""

import os
import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
root = here.parent
failed = False
for check in sorted((here / "checks" / "python").glob("*.py")):
    result = subprocess.run(
        [sys.executable, check],
        cwd=root,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    print(f"{'pass' if result.returncode == 0 else 'FAIL'}  {check.name}")
    print(result.stdout, end="")
    failed = failed or result.returncode != 0

# The tests run git in temporary repositories and delete them afterwards. A
# trace2 event target in the user's git config (a daemon that writes into each
# repository's `.git` after every command) races that cleanup, so the tests
# turn trace2 events off for their own git commands.
tests = subprocess.run(
    [sys.executable, "-m", "unittest", "discover", "-q", "-s", here / "tests"],
    cwd=root,
    env={**os.environ, "GIT_TRACE2_EVENT": "0"},
    stdout=subprocess.PIPE,
    stderr=subprocess.STDOUT,
    text=True,
)
print(f"{'pass' if tests.returncode == 0 else 'FAIL'}  tests/")
if tests.returncode != 0:
    print(tests.stdout, end="")
failed = failed or tests.returncode != 0
sys.exit(1 if failed else 0)
