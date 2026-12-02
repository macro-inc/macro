"""Run every check in this folder and fail if any fails.

Each other `checks/*.py` file is one check, run from the repository root.
"""

import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
failed = False
for check in sorted(here.glob("*.py")):
    if check.name == "run.py":
        continue
    result = subprocess.run(
        [sys.executable, check],
        cwd=here.parent,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    print(f"{'pass' if result.returncode == 0 else 'FAIL'}  {check.name}")
    print(result.stdout, end="")
    failed = failed or result.returncode != 0
sys.exit(1 if failed else 0)
