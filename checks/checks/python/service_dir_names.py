"""Every directory directly under services/ is named `<name>_service`.

One suffix makes services findable and tells them apart from crates. Only the
directory follows the rule: package, binary and deployed names may differ.
Every service follows it, so ALLOWED is empty: rename a new offender rather
than allowlisting it.
"""

import sys
from pathlib import Path

ALLOWED: set[str] = set()


def main() -> int:
    services = Path("services")
    names = {entry.name for entry in services.iterdir() if entry.is_dir()}
    failed = False
    for name in sorted(names - ALLOWED):
        if not name.endswith("_service"):
            print(f"services/{name}: rename to end in `_service`")
            failed = True
    for name in sorted(ALLOWED - names):
        print(f"checks/checks/python/service_dir_names.py: services/{name} no longer exists; remove it from ALLOWED")
        failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
