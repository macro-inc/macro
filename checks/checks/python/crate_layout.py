"""Every workspace member under crates/ sits at `crates/<group>/<name>`, or at
`crates/<group>/<name>/{core,inbound,outbound,cli}` for a hexagonal family. A
group may hold one level of subgroups: `crates/<group>/<subgroup>/<name>`, with
the same optional layer directories. A subgroup directory holds only crates
and families, never a package of its own.

Groups keep the tree navigable: no package sits loose under crates/, and there
is one client group, `crates/clients`. The workspace member list in the root
Cargo.toml is the truth. `crates/workspace_hack` is the only exemption.

Every Cargo package under crates/ or services/ is a workspace member or sits
under a path the root `exclude` lists (a standalone workspace such as a fuzz
crate). A package that is neither is built and checked by nothing.
"""
import os
import subprocess
import sys
import tomllib
from pathlib import Path

EXEMPT = {"crates/workspace_hack"}
LAYERS = ("core", "inbound", "outbound", "cli")


def member_shape(member: str) -> tuple[str, str] | None:
    """(crate or family directory, layer or "") for a member under crates/ in an
    allowed place, or None. A trailing layer directory names a family layer."""
    parts = member.split("/")
    if parts[0] != "crates" or len(parts) < 3:
        return None
    if parts[-1] in LAYERS and len(parts) in (4, 5):
        family, layer = parts[:-1], parts[-1]
    elif len(parts) in (3, 4):
        family, layer = parts, ""
    else:
        return None
    if any(part in LAYERS for part in family[2:]):
        return None
    return "/".join(family), layer


def dependency_tables(manifest: dict) -> list[tuple[str, dict]]:
    """(kind, table) for every dependency table, target-specific ones included;
    kind is "dependencies", "dev-dependencies" or "build-dependencies"."""
    kinds = ("dependencies", "dev-dependencies", "build-dependencies")
    tables = [(kind, manifest.get(kind, {})) for kind in kinds]
    for target in manifest.get("target", {}).values():
        tables += [(kind, target.get(kind, {})) for kind in kinds]
    return tables


def workspace_members(root: Path) -> list[str]:
    """Member directories of the root workspace, relative to `root`: the
    `members` globs, plus every path dependency they reach, which Cargo makes a
    member too, minus `exclude`."""
    root = root.resolve()
    root_manifest = tomllib.loads((root / "Cargo.toml").read_text())
    workspace = root_manifest["workspace"]
    excluded = {
        path.resolve()
        for pattern in workspace.get("exclude", [])
        for path in root.glob(pattern)
    }
    shared = workspace.get("dependencies", {})
    explicit = set()
    for pattern in workspace.get("members", []):
        explicit.update(path.resolve() for path in root.glob(pattern))
    if "package" in root_manifest:
        explicit.add(root)

    pending = list(explicit)
    members = set()
    while pending:
        path = pending.pop().resolve()
        manifest_path = path / "Cargo.toml"
        if (path in members or not manifest_path.is_file()
                or any(path == e or e in path.parents for e in excluded)
                or (path not in explicit and root not in path.parents)):
            continue

        manifest = tomllib.loads(manifest_path.read_text())
        declared_workspace = manifest.get("package", {}).get("workspace")
        if path not in explicit and (
            "workspace" in manifest
            or (declared_workspace and (path / declared_workspace).resolve() != root)
        ):
            continue
        if "package" not in manifest:
            continue

        members.add(path)
        for _, table in dependency_tables(manifest):
            for name, spec in table.items():
                if isinstance(spec, dict) and spec.get("workspace"):
                    spec = shared.get(name, {})
                    if isinstance(spec, dict) and "path" in spec:
                        pending.append(root / spec["path"])
                elif isinstance(spec, dict) and "path" in spec:
                    pending.append(path / spec["path"])
    return sorted(member.relative_to(root).as_posix() for member in members
                  if member.is_relative_to(root))


def unlisted_packages(root: Path) -> list[str]:
    """Cargo packages under crates/ or services/ that are neither workspace
    members nor under a path the root workspace excludes."""
    root = root.resolve()
    workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
    excluded = [
        path.resolve()
        for pattern in workspace.get("exclude", [])
        for path in root.glob(pattern)
    ]
    members = set(workspace_members(root))
    found = []
    for top in ("crates", "services"):
        if not (root / top).is_dir():
            continue
        for manifest in sorted((root / top).rglob("Cargo.toml")):
            directory = manifest.parent.resolve()
            relative = directory.relative_to(root)
            if any(part in ("target", "node_modules") for part in relative.parts):
                continue
            if relative.as_posix() in members:
                continue
            if any(directory == path or path in directory.parents for path in excluded):
                continue
            found.append(relative.as_posix())
    return found


def dashed_directories(root: Path) -> list[str]:
    """Tracked top-level directories and every ancestor of a Cargo manifest."""
    tracked = subprocess.check_output(
        ["git", "ls-files", "-z", "--", "crates", "services", "tooling"], cwd=root,
    )
    directories = set()
    for file in os.fsdecode(tracked).split("\0"):
        parts = file.split("/")
        if len(parts) <= 2:
            continue
        directories.add("/".join(parts[:2]))
        if parts[-1] == "Cargo.toml":
            directories.update("/".join(parts[:end]) for end in range(3, len(parts)))
    return sorted(directory for directory in directories if "-" in directory.rsplit("/", 1)[1])


def problems(root: Path) -> list[str]:
    found = [
        f"{package}: add it to the root workspace members, or list it in the"
        " workspace `exclude` if it is a standalone workspace"
        for package in unlisted_packages(root)
    ]
    found.extend(f"{path}: use underscores in directory names" for path in dashed_directories(root))
    members = workspace_members(root)
    for member in members:
        if not member.startswith("crates/") or member in EXEMPT:
            continue
        shape = member_shape(member)
        if shape is None:
            found.append(f"{member}: move to crates/<group>[/<subgroup>]/<name>"
                         " or crates/<group>[/<subgroup>]/<name>/{core,inbound,outbound,cli}")
            continue
        family = shape[0].split("/")
        if len(family) == 4:
            subgroup = "/".join(family[:3])
            if subgroup in members or (root / subgroup / "Cargo.toml").is_file():
                found.append(f"{member}: {subgroup} is a package; a subgroup holds only crates"
                             " and families, so move one of them")
    singular_client_group = Path("crates") / "client"
    if (root / singular_client_group).exists():
        found.append(f"{singular_client_group}: merge into crates/clients, the one client group")
    return found


def main() -> int:
    found = problems(Path("."))
    for problem in found:
        print(problem)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
