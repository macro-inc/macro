"""A pull request titled `fix...` adds its postmortem under postmortems/.

Every bug fix records its symptom, root cause and prevention so the next fix in
the same area can find it (postmortems/README.md, the `postmortem` skill). The
file is `postmortems/<YYYY>/<YYYY-MM-DD>-pr<N>-<slug>.md`, named with this PR's
number.

CI's repository checks set PR_TITLE, PR_NUMBER and PR_BASE, the commit the
PR's changes are diffed against; the PR's added and changed files are
`git diff PR_BASE HEAD`. Without PR_TITLE (locally, or under `checks/run.py`
outside a pull request) there is no pull request to check, so it passes. To
check a branch by hand: `PR_TITLE='fix(x): y' PR_NUMBER=123
PR_BASE=origin/main python3 checks/checks/python/postmortem_for_fix.py`.
"""

import os
import re
import subprocess
import sys

FIX_TITLE = re.compile(r"^fix\b", re.IGNORECASE)


def changed_files(base: str) -> list[str]:
    """Files added or changed since `base`, NUL-separated so any name stays one path."""
    diff = subprocess.run(
        ["git", "diff", "-z", "--name-only", "--no-renames", "--diff-filter=d", base, "HEAD"],
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    )
    return [path for path in diff.stdout.split("\0") if path]


def main() -> int:
    title = os.environ.get("PR_TITLE", "").strip()
    if not title:
        return 0
    if not FIX_TITLE.match(title):
        return 0
    number = os.environ["PR_NUMBER"]
    files = changed_files(os.environ["PR_BASE"])
    name = re.compile(rf"^postmortems/\d{{4}}/\d{{4}}-\d{{2}}-\d{{2}}-pr{number}-[a-z0-9-]+\.md$")
    if any(name.match(path) for path in files):
        return 0
    print(
        f"postmortems/: a fix PR adds postmortems/<YYYY>/<YYYY-MM-DD>-pr{number}-<slug>.md "
        "from postmortems/TEMPLATE.md (see the `postmortem` skill)"
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
