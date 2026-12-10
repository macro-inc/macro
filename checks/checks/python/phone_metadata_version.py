"""The server's phone numbering plans are the web phone field's.

`crates/types/primitives/phone_number/metadata.min.json` is a copy of
libphonenumber-js's min metadata, so the server refuses exactly the numbers the
web app's phone field refuses. Its `Cargo.toml` records the libphonenumber-js
version it was copied from; this compares that with the version `bun.lock`
installs, so a libphonenumber-js bump without a fresh copy fails here instead
of the two sides drifting apart.
"""

import re
import sys
import tomllib
from pathlib import Path

LOCK = Path("bun.lock")
CRATE = Path("crates/types/primitives/phone_number")
FIX = (
    f"copy node_modules/libphonenumber-js/metadata.min.json over {CRATE}/metadata.min.json "
    f"and set [package.metadata.libphonenumber-js] version in {CRATE}/Cargo.toml"
)
LOCKED = re.compile(r'"libphonenumber-js": \["libphonenumber-js@([^"]+)"')


def main() -> int:
    installed = set(LOCKED.findall(LOCK.read_text(encoding="utf-8")))
    if len(installed) != 1:
        print(f"{LOCK}: expected one libphonenumber-js version, found {sorted(installed) or 'none'}; {FIX}")
        return 1
    with (CRATE / "Cargo.toml").open("rb") as file:
        manifest = tomllib.load(file)
    copied = manifest.get("package", {}).get("metadata", {}).get("libphonenumber-js", {}).get("version")
    (version,) = installed
    if copied != version:
        print(f"{CRATE}/metadata.min.json comes from libphonenumber-js {copied} but bun.lock installs {version}; {FIX}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
