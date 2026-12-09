"""The CEF version desktop-cef loads matches the one cef-codecs.json pins.

`nix/tauri-desktop.nix` asserts that the `cef` crate's build metadata in
`apps/web/tauri/desktop-cef/Cargo.lock` (the CEF version it loads) equals the
version before `+` in `cef-codecs.json` (`cefVersion`). A `cef` bump without a
new codecs manifest fails only the macOS release build, at evaluation, since PR
CI never evaluates the macOS app (an incomplete manifest stopped a release tag
that way before). This compares the two files the way the Nix does.
"""

import json
import sys
import tomllib
from pathlib import Path

LOCK = Path("apps/web/tauri/desktop-cef/Cargo.lock")
MANIFEST = Path("apps/web/tauri/desktop-cef/cef-codecs.json")
FIX = "run the `Build CEF with codecs` workflow (build_cef_codecs.yml) for that CEF version and update cef-codecs.json"


def main() -> int:
    with LOCK.open("rb") as file:
        lock = tomllib.load(file)
    cef = next((package for package in lock.get("package", []) if package.get("name") == "cef"), None)
    if cef is None:
        print(f"{LOCK}: no `cef` package; update checks/checks/python/cef_codecs_version.py if desktop-cef no longer uses it")
        return 1
    loads = cef["version"].split("+")[-1]
    try:
        pins = json.loads(MANIFEST.read_text(encoding="utf-8"))["cefVersion"].split("+")[0]
    except (OSError, ValueError, KeyError, AttributeError) as error:
        print(f"{MANIFEST}: no readable `cefVersion` ({error}); Nix cannot evaluate the macOS app; {FIX}")
        return 1
    if loads != pins:
        print(f"{MANIFEST}: desktop-cef loads CEF {loads} but cef-codecs.json pins {pins}; {FIX}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
