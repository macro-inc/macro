"""Keep workspace manifests visible to the local conversion image.

The filtered install needs every workspace manifest to read the frozen
lockfile. The Docker context uses literal includes to avoid walking
unrelated directories that may contain container-owned volumes.
"""

import json
from pathlib import Path

IGNORE = Path("docker/lexical-service.local.Dockerfile.dockerignore")


def main() -> int:
    members = json.loads(Path("package.json").read_text())["workspaces"]["packages"]
    included = {line[1:] for line in IGNORE.read_text().splitlines() if line.startswith("!")}
    failed = False
    for member in members:
        manifest = Path(member) / "package.json"
        if any(str(path) in included for path in (manifest, *manifest.parents)):
            continue
        print(f"{IGNORE}: add !{manifest} for the local workspace install")
        failed = True
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
