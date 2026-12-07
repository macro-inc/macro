"""mj locks the same OpenTelemetry crates as the root workspace.

mj (`tooling/mj`) is its own Cargo workspace with its own lockfile, so the
devshell can build it before the workspace. It uses the OpenTelemetry SDK
directly; if its versions drift from the workspace's, build telemetry and the
services speak different SDK versions and an upgrade has to be done twice.
This compares every `opentelemetry*` package mj locks with the versions the
root `Cargo.lock` locks.
"""

import sys
import tomllib
from pathlib import Path

ROOT_LOCK = Path("Cargo.lock")
MJ_LOCK = Path("tooling/mj/Cargo.lock")
PREFIX = "opentelemetry"
FIX = "bump the opentelemetry crates in tooling/mj/Cargo.toml and run `cargo update` there"


def locked(path: Path) -> dict[str, set[str]]:
    with path.open("rb") as file:
        lock = tomllib.load(file)
    versions: dict[str, set[str]] = {}
    for package in lock.get("package", []):
        if package.get("name", "").startswith(PREFIX):
            versions.setdefault(package["name"], set()).add(package["version"])
    return versions


def main() -> int:
    root = locked(ROOT_LOCK)
    findings = []
    for name, versions in sorted(locked(MJ_LOCK).items()):
        if name not in root:
            findings.append(f"{MJ_LOCK}: {name} is not in the root workspace; use a crate the workspace uses")
            continue
        for version in sorted(versions - root[name]):
            wanted = ", ".join(sorted(root[name]))
            findings.append(f"{MJ_LOCK}: {name} {version}, but the root workspace locks {wanted}; {FIX}")
    for finding in findings:
        print(finding)
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
