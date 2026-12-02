"""Run every repository check and fail if any fails.

Each `checks/checks/python/*.py` file is one check, run from the repository
root. Checks in other languages get a sibling folder of `checks/checks/`.
"""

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

tests = subprocess.run(
    [sys.executable, "-m", "unittest", "discover", "-q", "-s", here / "tests"],
    cwd=root,
    stdout=subprocess.PIPE,
    stderr=subprocess.STDOUT,
    text=True,
)
print(f"{'pass' if tests.returncode == 0 else 'FAIL'}  tests/")
if tests.returncode != 0:
    print(tests.stdout, end="")
failed = failed or tests.returncode != 0
sys.exit(1 if failed else 0)
