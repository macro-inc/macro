"""Every file the native apps' Rust code reads at compile time is in each build's sources.

The desktop, iOS and Android apps compile the crates of `apps/web/tauri` (and
`apps/web/tauri/desktop-cef`) with the files those crates read at compile time:
`include_str!`, `include_bytes!`, `include!`, `sqlx::migrate!` and
`query_file!` paths, and the `cargo:rerun-if-changed` inputs of their build
scripts.

- Every such file must be tracked by Git: the Windows, iOS and Android builds
  compile from a clean checkout, where an untracked file is missing.
- The Linux AppImage and the macOS app are built by Nix from a filtered source
  (`nix/tauri-desktop.nix`). Crane keeps only Rust and Cargo files, so every
  other file must be listed there by hand. A file missing from that list fails
  only the release build, after merge: `unrecorded.schema` stopped five
  release tags in a row this way.

This reads files only (no cargo, no Nix), so it takes well under a second.
"""

import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

NIX_FILE = "nix/tauri-desktop.nix"


@dataclass(frozen=True)
class Build:
    """A Nix-built native package: the Rust workspace it compiles and where its source list is."""

    name: str
    workspace: str
    # The text that starts the attribute set holding the source list, and the
    # attribute name whose `lib.fileset.unions [ ... ]` is that list.
    owner: str
    attribute: str
    # Files the builder adds by itself (crane-tauri adds the Tauri config, icons and capabilities).
    implicit: tuple[str, ...] = ()


BUILDS = (
    Build(
        name="Linux AppImage (.#tauri-desktop-appimage)",
        workspace="apps/web/tauri",
        owner="tauri = crane-tauri.lib.buildTauriApp",
        attribute="extraFileset",
        implicit=(
            "apps/web/tauri/src-tauri/tauri.conf.json",
            "apps/web/tauri/src-tauri/icons",
            "apps/web/tauri/src-tauri/capabilities",
        ),
    ),
    Build(
        name="macOS app (.#tauri-desktop-cef-app, .#tauri-desktop-dmg)",
        workspace="apps/web/tauri/desktop-cef",
        owner="cefAppSrc = lib.fileset.toSource",
        attribute="fileset",
    ),
)

# Files read only under a `#[cfg(target_os = ...)]` the Nix desktop builds don't compile, so they
# need no place in those builds' sources (they still must be tracked). A stale entry fails.
NOT_IN_DESKTOP_BUILDS: dict[str, str] = {
    "apps/web/tauri/callkit_plugin/src/android-init.js": "Android only: the call-kit plugin's js_init_script",
}

# Identifiers in a source list that stand for crane's common Cargo sources.
CARGO_SOURCE_NAMES = {"cefCargoSources"}

DEPENDENCY_TABLES = ("dependencies", "build-dependencies")

# Literal paths only; computed paths (OUT_DIR, format!) are skipped.
STRING = r'"((?:[^"\\]|\\.)*)"'
FILE_RELATIVE = re.compile(r"\binclude(?:_str|_bytes)?!\s*\(\s*" + STRING + r"\s*\)")
MANIFEST_RELATIVE = [
    re.compile(
        r"\binclude(?:_str|_bytes)?!\s*\(\s*concat!\s*\(\s*env!\s*\(\s*\"CARGO_MANIFEST_DIR\"\s*\)\s*,\s*"
        + STRING
        + r"\s*\)\s*\)"
    ),
    re.compile(r"\bquery_file(?:_as|_scalar)?(?:_unchecked)?!\s*\(\s*(?:[\w:<>]+\s*,\s*)?" + STRING),
]
MIGRATE = re.compile(r"\bmigrate!\s*\(\s*(?:" + STRING + r")?\s*\)")
RERUN_IF_CHANGED = re.compile(r"cargo::?rerun-if-changed=([^\"{}\s]+)")
TEST_MODULE = re.compile(r"^\s*#\[cfg\(test\)\]", re.MULTILINE)
LINE_COMMENT = re.compile(r"//[^\n]*")


@dataclass(frozen=True)
class Read:
    """A file a crate reads at compile time, and where it says so."""

    path: str
    crate: str
    at: str


def normalize(path: PurePosixPath) -> str:
    parts: list[str] = []
    for part in path.parts:
        if part == "..":
            if parts:
                parts.pop()
        elif part != ".":
            parts.append(part)
    return "/".join(parts)


def tracked_files() -> set[str]:
    out = subprocess.run(["git", "ls-files", "-z"], check=True, capture_output=True, text=True).stdout
    return {name for name in out.split("\0") if name}


def manifest(directory: str) -> dict:
    with open(Path(directory) / "Cargo.toml", "rb") as file:
        return tomllib.load(file)


def path_dependencies(data: dict) -> list[str]:
    """The `path` of every dependency and build-dependency, target-specific ones included."""
    tables = [data.get(name, {}) for name in DEPENDENCY_TABLES]
    for target in data.get("target", {}).values():
        tables.extend(target.get(name, {}) for name in DEPENDENCY_TABLES)
    workspace = data.get("workspace", {}).get("dependencies", {})
    paths = []
    for table in tables:
        for spec in table.values():
            if isinstance(spec, dict) and "path" in spec:
                paths.append(spec["path"])
    for spec in workspace.values():
        if isinstance(spec, dict) and "path" in spec:
            paths.append(spec["path"])
    for patches in data.get("patch", {}).values():
        for spec in patches.values():
            if isinstance(spec, dict) and "path" in spec:
                paths.append(spec["path"])
    return paths


def locked_path_crates(workspace: str) -> set[str]:
    """Names of the path crates in the workspace's Cargo.lock: what it really builds, optional ones resolved."""
    with open(Path(workspace) / "Cargo.lock", "rb") as file:
        lock = tomllib.load(file)
    return {package["name"] for package in lock.get("package", []) if "source" not in package}


def crates_of(workspace: str) -> dict[str, str]:
    """Directory -> package name of every path crate the workspace builds (dev-dependencies left out)."""
    locked = locked_path_crates(workspace)
    root = manifest(workspace)
    queue = [normalize(PurePosixPath(workspace) / member) for member in root.get("workspace", {}).get("members", [])]
    if "package" in root:
        queue.append(workspace)
    queue.extend(normalize(PurePosixPath(workspace) / path) for path in path_dependencies(root))
    crates: dict[str, str] = {}
    while queue:
        directory = queue.pop()
        if directory in crates or not (Path(directory) / "Cargo.toml").is_file():
            continue
        data = manifest(directory)
        crates[directory] = data.get("package", {}).get("name", directory)
        queue.extend(normalize(PurePosixPath(directory) / path) for path in path_dependencies(data))
    return {directory: name for directory, name in crates.items() if name in locked}


TEST_DIRS = {"test", "tests", "testing", "fixtures", "benches", "examples", "target"}
TEST_FILE = re.compile(r"(^|_)tests?\.rs$")


def built_sources(crate: str, tracked: set[str]) -> list[str]:
    """The crate's Rust files that a release build compiles: not test modules, tests, benches or examples."""
    prefix = crate + "/"
    found = []
    for name in tracked:
        if not name.startswith(prefix) or not name.endswith(".rs"):
            continue
        parts = name[len(prefix) :].split("/")
        if TEST_DIRS.intersection(parts[:-1]) or TEST_FILE.search(parts[-1]):
            continue
        found.append(name)
    return sorted(found)


def reads_of(crate: str, package: str, tracked: set[str]) -> list[Read]:
    reads: list[Read] = []
    for source in built_sources(crate, tracked):
        text = Path(source).read_text(encoding="utf-8", errors="replace")
        # Code after the first `#[cfg(test)]` is test code in this repository's layout.
        test = TEST_MODULE.search(text)
        if test is not None:
            text = text[: test.start()]
        text = LINE_COMMENT.sub("", text)
        here = PurePosixPath(source).parent

        def line(match: re.Match) -> str:
            return f"{source}:{text.count(chr(10), 0, match.start()) + 1}"

        for match in FILE_RELATIVE.finditer(text):
            reads.append(Read(normalize(here / match.group(1)), package, line(match)))
        for pattern in MANIFEST_RELATIVE:
            for match in pattern.finditer(text):
                reads.append(Read(normalize(PurePosixPath(crate) / match.group(1).lstrip("/")), package, line(match)))
        for match in MIGRATE.finditer(text):
            reads.append(Read(normalize(PurePosixPath(crate) / (match.group(1) or "migrations")), package, line(match)))
        if PurePosixPath(source).name == "build.rs":
            # A rerun-if-changed path may be optional or generated; only tracked ones are inputs it reads.
            for match in RERUN_IF_CHANGED.finditer(text):
                path = normalize(PurePosixPath(crate) / match.group(1))
                if files_under(path, tracked):
                    reads.append(Read(path, package, line(match)))
    return reads


@dataclass(frozen=True)
class Entry:
    """One entry of a Nix source list: a path (file or directory), optionally only files with an extension."""

    path: str
    extension: str | None = None

    def covers(self, name: str) -> bool:
        inside = name == self.path or name.startswith(self.path + "/")
        return inside and (self.extension is None or name.endswith("." + self.extension))


NIX_PATH = re.compile(r"^\.\./([\w./-]*)$")
NIX_FILTER = re.compile(r'^\(lib\.fileset\.fileFilter \(file: file\.hasExt "(\w+)"\) \.\./([\w./-]+)\)$')


def source_list(nix: str, build: Build) -> tuple[list[Entry], bool, list[str]]:
    """The build's hand-kept source entries, whether it lists crane's Cargo sources, and problems reading it."""
    start = nix.find(build.owner)
    if start < 0:
        return [], False, [f"{NIX_FILE}: `{build.owner}` not found; update BUILDS in checks/checks/python/native_build_inputs.py"]
    opening = re.compile(re.escape(build.attribute) + r"\s*=\s*lib\.fileset\.unions\s*\[").search(nix, start)
    if opening is None:
        return [], False, [f"{NIX_FILE}: no `{build.attribute} = lib.fileset.unions [` after `{build.owner}`"]
    body = nix[opening.end() : nix.index("];", opening.end())]
    entries: list[Entry] = []
    cargo = False
    problems = []
    for raw in body.splitlines():
        item = raw.split("#", 1)[0].strip()
        if not item:
            continue
        if item in CARGO_SOURCE_NAMES:
            cargo = True
        elif (match := NIX_PATH.match(item)) is not None:
            entries.append(Entry(match.group(1).rstrip("/")))
        elif (match := NIX_FILTER.match(item)) is not None:
            entries.append(Entry(match.group(2).rstrip("/"), match.group(1)))
        else:
            problems.append(
                f"{NIX_FILE}: `{item}` in {build.attribute} of `{build.owner}` is not a form this check reads; "
                "teach checks/checks/python/native_build_inputs.py (source_list) about it"
            )
    return entries, cargo, problems


def cargo_source(name: str) -> bool:
    """What crane's commonCargoSources keeps: Rust files, TOML files and Cargo.lock."""
    base = PurePosixPath(name).name
    return base.endswith(".rs") or base.endswith(".toml") or base == "Cargo.lock"


def files_under(path: str, tracked: set[str]) -> list[str]:
    if path in tracked:
        return [path]
    return sorted(name for name in tracked if name.startswith(path + "/"))


def check(tracked: set[str], nix: str) -> list[str]:
    findings: list[str] = []
    allowed_used: set[str] = set()
    for build in BUILDS:
        entries, lists_cargo, problems = source_list(nix, build)
        findings.extend(problems)
        if problems:
            continue
        entries += [Entry(path) for path in build.implicit]
        seen: set[str] = set()
        for crate, package in sorted(crates_of(build.workspace).items()):
            for read in reads_of(crate, package, tracked):
                files = files_under(read.path, tracked)
                if not files:
                    key = f"missing:{read.path}"
                    if key not in seen:
                        seen.add(key)
                        findings.append(
                            f"{read.at}: {read.crate} reads `{read.path}` at compile time, but Git does not track it, "
                            "so builds from a clean checkout (Windows, iOS, Android, Nix) cannot find it"
                        )
                    continue
                for name in files:
                    in_cargo = cargo_source(name)  # crane-tauri always adds commonCargoSources for the AppImage
                    if build.attribute == "fileset" and not lists_cargo:
                        in_cargo = False
                    if in_cargo or any(entry.covers(name) for entry in entries):
                        continue
                    if name in NOT_IN_DESKTOP_BUILDS:
                        allowed_used.add(name)
                        continue
                    key = f"{build.name}:{name}"
                    if key in seen:
                        continue
                    seen.add(key)
                    findings.append(
                        f"{read.at}: {read.crate} reads `{name}` at compile time, but it is not in the sources of the "
                        f"{build.name}; add it to `{build.attribute}` after `{build.owner}` in {NIX_FILE}"
                    )
    for name in sorted(set(NOT_IN_DESKTOP_BUILDS) - allowed_used):
        findings.append(
            f"checks/checks/python/native_build_inputs.py: `{name}` is in NOT_IN_DESKTOP_BUILDS but no build "
            "needs it allowed any more; remove it"
        )
    return findings


def main() -> int:
    findings = check(tracked_files(), Path(NIX_FILE).read_text(encoding="utf-8"))
    for finding in findings:
        print(finding)
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
