"""A pull request titled `fix...` adds its postmortem under postmortems/.

Every bug fix records its symptom, root cause and prevention so the next fix in
the same area can find it (postmortems/README.md, the `postmortem` skill). The
file is `postmortems/<YYYY>/<YYYY-MM-DD>-pr<N>-<slug>.md`, named with this PR's
number.

Runs in CI's PR Postmortem Check, which sets PR_TITLE and PR_NUMBER and passes
the PR's added and changed files in PR_FILES, one per line. Without PR_TITLE
(locally, or under `checks/run.py`) there is no pull request to check, so it
passes.
"""

import os
import re
import sys

FIX_TITLE = re.compile(r"^fix\b", re.IGNORECASE)


def main() -> int:
    title = os.environ.get("PR_TITLE", "").strip()
    if not title:
        return 0
    if not FIX_TITLE.match(title):
        return 0
    number = os.environ["PR_NUMBER"]
    files = os.environ.get("PR_FILES", "").split()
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
