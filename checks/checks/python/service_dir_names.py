"""Every directory directly under services/ is named `<name>_service`.

One suffix makes services findable and tells them apart from crates. Only the
directory follows the rule: package, binary and deployed names may differ.

Only directories that hold tracked files count, so a leftover untracked
directory (such as `node_modules` from a renamed service) never fails it.
"""

import subprocess
import sys


def tracked_service_dirs() -> set[str]:
    """Names of the directories directly under services/ that git tracks."""
    out = subprocess.run(
        ["git", "ls-files", "-z", "--", "services"],
        capture_output=True,
        check=True,
    ).stdout.decode()
    return {
        path.split("/")[1]
        for path in out.split("\0")
        if path.count("/") >= 2
    }


def main() -> int:
    failed = False
    for name in sorted(tracked_service_dirs()):
        if not name.endswith("_service"):
            print(f"services/{name}: rename to end in `_service`")
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
