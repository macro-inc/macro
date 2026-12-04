"""Every file the native apps' Rust code reads at compile time is in each build's sources.

The desktop, iOS and Android apps compile the crates of `apps/web/tauri` (and
`apps/web/tauri/desktop-cef`) with the files those crates read at compile time:
`include_str!`, `include_bytes!`, `include!`, `sqlx::migrate!` and
`query_file!` paths, and the tracked `cargo:rerun-if-changed` inputs of their
build scripts (a literal, or a string bound to the `{name}` it prints). Test
code (`#[cfg(test)]` items, test directories) and `src/bin` binaries are not
compiled into the apps and are skipped; feature-gated code is not, so a read
behind a feature the apps leave off may need an entry in NOT_IN_DESKTOP_BUILDS.
Files the Tauri configs name (`version`, `infoPlist`) are not modelled.

- Every such file must be tracked by Git: the Windows, iOS and Android builds
  compile from a clean checkout, where an untracked file is missing.
- The Linux AppImage and the macOS app are built by Nix from a filtered source
  (`nix/tauri-desktop.nix`). Crane keeps only Rust and Cargo files, so every
  other file must be listed there by hand. A file missing from that list fails
  only the release build, after merge: `unrecorded.schema` stopped five
  release tags in a row this way.

This reads files only (no cargo, no Nix), so it takes well under a second.
"""

import functools
import glob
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

# Paths the builder adds with `lib.fileset.maybeMissing`: absent is fine.
OPTIONAL_IMPLICIT = {"apps/web/tauri/src-tauri/capabilities"}

# Identifiers in a source list that stand for crane's common Cargo sources.
CARGO_SOURCE_NAMES = {"cefCargoSources"}

DEPENDENCY_TABLES = ("dependencies", "build-dependencies")

# Literal paths only, plain or raw strings; computed paths (OUT_DIR, format!) are skipped.
STRING = r'(?:r#*)?"((?:[^"\\]|\\.)*)"#*'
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
RERUN_IF_CHANGED = re.compile(r"cargo::?rerun-if-changed=(?:\{(\w+)\}|([^\"{}\s]+))")
TEST_ITEM = re.compile(r"#\[cfg\(test\)\]")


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


@functools.cache
def manifest(directory: str) -> dict:
    with open(Path(directory) / "Cargo.toml", "rb") as file:
        return tomllib.load(file)


@functools.cache
def workspace_root(directory: str) -> str | None:
    """The nearest directory at or above `directory` whose Cargo.toml has a [workspace] table."""
    path = PurePosixPath(directory)
    for candidate in [path, *path.parents]:
        cargo = Path(candidate) / "Cargo.toml"
        if cargo.is_file() and "workspace" in manifest(str(candidate)):
            return str(candidate)
    return None


def dependency_paths(directory: str, data: dict) -> list[str]:
    """Repository paths of the crate's path dependencies and build-dependencies, target-specific
    ones and `{ workspace = true }` ones included; dev-dependencies are left out."""
    tables = [data.get(name, {}) for name in DEPENDENCY_TABLES]
    for target in data.get("target", {}).values():
        tables.extend(target.get(name, {}) for name in DEPENDENCY_TABLES)
    root = workspace_root(directory)
    inherited = manifest(root).get("workspace", {}).get("dependencies", {}) if root is not None else {}
    paths = []
    for table in tables:
        for name, spec in table.items():
            if not isinstance(spec, dict):
                continue
            if "path" in spec:
                paths.append(normalize(PurePosixPath(directory) / spec["path"]))
            elif spec.get("workspace") is True and root is not None:
                shared = inherited.get(spec.get("package", name))
                if isinstance(shared, dict) and "path" in shared:
                    paths.append(normalize(PurePosixPath(root) / shared["path"]))
    for patches in data.get("patch", {}).values():
        for spec in patches.values():
            if isinstance(spec, dict) and "path" in spec:
                paths.append(normalize(PurePosixPath(directory) / spec["path"]))
    return paths


def locked_path_crates(workspace: str) -> set[str]:
    """Names of the path crates in the workspace's Cargo.lock: what it really builds, optional ones resolved."""
    with open(Path(workspace) / "Cargo.lock", "rb") as file:
        lock = tomllib.load(file)
    return {package["name"] for package in lock.get("package", []) if "source" not in package}


def crates_of(workspace: str) -> tuple[dict[str, str], set[str]]:
    """Directory -> package name of every path crate the workspace's Cargo.lock builds, and the
    locked path crates this could not find (a dependency form it does not read)."""
    locked = locked_path_crates(workspace)
    root = manifest(workspace)
    queue = [
        normalize(PurePosixPath(found))
        for member in root.get("workspace", {}).get("members", [])
        for found in sorted(glob.glob(str(PurePosixPath(workspace) / member)))
    ]
    if "package" in root:
        queue.append(workspace)
    queue.extend(dependency_paths(workspace, root))
    crates: dict[str, str] = {}
    while queue:
        directory = queue.pop()
        if directory in crates or not (Path(directory) / "Cargo.toml").is_file():
            continue
        data = manifest(directory)
        crates[directory] = data.get("package", {}).get("name", directory)
        queue.extend(dependency_paths(directory, data))
    built = {directory: name for directory, name in crates.items() if name in locked}
    return built, locked - set(built.values())


TEST_DIRS = {"test", "tests", "testing", "fixtures", "benches", "examples", "target"}
TEST_FILE = re.compile(r"(^|_)tests?\.rs$")


def built_sources(crate: str, tracked: set[str]) -> list[str]:
    """The crate's Rust files that the apps compile: not test modules, tests, benches, examples or
    `src/bin` binaries."""
    prefix = crate + "/"
    found = []
    for name in tracked:
        if not name.startswith(prefix) or not name.endswith(".rs"):
            continue
        parts = name[len(prefix) :].split("/")
        if TEST_DIRS.intersection(parts[:-1]) or TEST_FILE.search(parts[-1]) or parts[:2] == ["src", "bin"]:
            continue
        # A nested directory with its own Cargo.toml is another crate (a fuzz target, say), not this one.
        if any(f"{prefix}{'/'.join(parts[:depth])}/Cargo.toml" in tracked for depth in range(1, len(parts))):
            continue
        found.append(name)
    return sorted(found)


RAW_STRING = re.compile(r'b?r(#*)"')
CHAR = re.compile(r"'(?:\\.|[^\\'])'")  # a char literal, not a lifetime


def skip_literal(text: str, i: int) -> int:
    """If a string or char literal starts at i, the index just after it; otherwise i."""
    c = text[i]
    if c in "br" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
        raw = RAW_STRING.match(text, i)
        if raw is not None:
            close = '"' + raw.group(1)
            end = text.find(close, raw.end())
            return len(text) if end < 0 else end + len(close)
    if c == '"':
        j = i + 1
        while j < len(text) and text[j] != '"':
            j += 2 if text[j] == "\\" else 1
        return j + 1
    if c == "'":
        char = CHAR.match(text, i)
        return char.end() if char is not None else i
    return i


def code_only(text: str) -> str:
    """The source with comments and `#[cfg(test)]` items blanked out; strings and lines kept."""
    out = list(text)

    def blank(start: int, end: int) -> None:
        for k in range(start, end):
            if out[k] != "\n":
                out[k] = " "

    i, n = 0, len(text)
    while i < n:
        after = skip_literal(text, i)
        if after != i:
            i = after
        elif text.startswith("//", i):
            end = text.find("\n", i)
            end = n if end < 0 else end
            blank(i, end)
            i = end
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            blank(i, j)
            i = j
        else:
            i += 1
    code = "".join(out)
    for match in TEST_ITEM.finditer(code):
        # The item the attribute gates: up to its `;`, or its `{ ... }` block.
        j, depth = match.end(), 0
        while j < n:
            after = skip_literal(code, j)
            if after != j:
                j = after
                continue
            if code[j] == ";" and depth == 0:
                j += 1
                break
            if code[j] == "{":
                depth += 1
            elif code[j] == "}":
                depth -= 1
                if depth == 0:
                    j += 1
                    break
            j += 1
        blank(match.start(), j)
    return "".join(out)


def reads_of(crate: str, package: str, tracked: set[str]) -> list[Read]:
    reads: list[Read] = []
    for source in built_sources(crate, tracked):
        text = Path(source).read_text(encoding="utf-8", errors="replace")
        if not any(word in text for word in ("include", "migrate!", "query_file", "rerun-if-changed")):
            continue
        text = code_only(text)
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
            # `{name}` is resolved against a string bound to that name in the same file.
            for match in RERUN_IF_CHANGED.finditer(text):
                literal = match.group(2)
                if match.group(1) is not None:
                    bound = re.search(
                        r"\b(?:let|const|static)\s+" + re.escape(match.group(1)) + r"\b[^=;]*=\s*" + STRING, text
                    )
                    literal = bound.group(1) if bound is not None else None
                if literal is None:
                    continue
                path = normalize(PurePosixPath(crate) / literal)
                if files_under(path, tracked):
                    reads.append(Read(path, package, line(match)))
    return reads


@dataclass(frozen=True)
class Entry:
    """One entry of a Nix source list: a path (file or directory), optionally only files with an extension."""

    path: str
    extension: str | None = None

    def covers(self, name: str) -> bool:
        inside = self.path == "" or name == self.path or name.startswith(self.path + "/")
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
            entries.append(Entry(normalize(PurePosixPath(match.group(1)))))
        elif (match := NIX_FILTER.match(item)) is not None:
            entries.append(Entry(normalize(PurePosixPath(match.group(2))), match.group(1)))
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
    seen: set[str] = set()
    for build in BUILDS:
        entries, lists_cargo, problems = source_list(nix, build)
        findings.extend(problems)
        if problems:
            continue
        entries += [Entry(path) for path in build.implicit]
        for entry in entries:
            # `lib.fileset.unions` throws on a path that does not exist, and a flake source holds
            # only tracked files, so a stale entry fails the build at evaluation.
            if entry.path in OPTIONAL_IMPLICIT:
                continue
            if entry.path and not files_under(entry.path, tracked):
                where = (
                    f"`{entry.path}`, which the builder adds for the {build.name},"
                    if entry.path in build.implicit
                    else f"`../{entry.path}` in `{build.attribute}` after `{build.owner}`"
                )
                findings.append(
                    f"{NIX_FILE}: {where} is not a tracked file or directory, so Nix cannot evaluate the "
                    f"{build.name}; remove it, restore the file, or wrap it in `lib.fileset.maybeMissing`"
                )
        crates, unfound = crates_of(build.workspace)
        for name in sorted(unfound):
            findings.append(
                f"{build.workspace}/Cargo.lock: path crate `{name}` is built but this check could not find its "
                "directory through the workspace's path dependencies; teach crates_of in "
                "checks/checks/python/native_build_inputs.py how it is reached"
            )
        for crate, package in sorted(crates.items()):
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
