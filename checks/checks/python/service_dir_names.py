"""Every directory directly under services/ is named `<name>_service`.

One suffix makes services findable and tells them apart from crates. Only the
directory follows the rule: package, binary and deployed names may differ.
"""

import sys
from pathlib import Path


def main() -> int:
    failed = False
    for entry in sorted(Path("services").iterdir()):
        if entry.is_dir() and not entry.name.endswith("_service"):
            print(f"services/{entry.name}: rename to end in `_service`")
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
