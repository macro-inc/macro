#!/usr/bin/env python3
"""Write bazel/js/web_inputs.bzl: the files outside apps/web, packages/ and
services/ai_editing_service that the web tools read (tsc, Vitest, Vite).

    tooling/bazel-experiment/js/web_inputs.py          # rewrite the file
    tooling/bazel-experiment/js/web_inputs.py --check  # exit 1 if stale

Those three trees are inputs as a whole (apps/web/BUILD.bazel). Web code also
reads fixtures, schemas and golden files elsewhere in the repository: `?raw`
imports of static_assets/schema.graphql, tests that load a Rust crate's
fixtures, scripts that read apps/web/tauri config. A missing one fails only the
test that reads it, so the list is generated, not hand-kept, the way Gazelle
keeps BUILD files current.

The scan takes every quoted string in the web trees' code (and every path-like
word in their shell scripts) that resolves to a tracked file or directory
outside them (apps/web/tauri counts as outside): relative to the file, to its
package (a script's working directory) or to the repository root. Code and
scripts found that way are scanned in turn: a test runs a script under
tooling/ that reads apps/web/tauri. Lines that are comments are skipped:
web code often points at the Rust it mirrors (`// crates/foo/src/bar.rs`)
without reading it. A directory brings its tracked files, images aside, when it holds
at most DIR_LIMIT of them (DIR_BYTES in all) and is not a crate or service root;
the others are listed in the output as skipped, since they are named for
their code and would tie every web action to Rust edits. EXTRA covers reads
the scan cannot see. The output groups files by the Bazel package that owns
them: a Rust BUILD file appearing under crates/ moves its files to that
package, which then calls web_inputs() as well.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
OUT = REPO / "bazel/js/web_inputs.bzl"
TREES = ("apps/web/", "packages/", "services/ai_editing_service/")
OUTSIDE_IN_TREES = ("apps/web/tauri/",)
CODE = re.compile(r"\.(?:[cm]?[jt]sx?|mts|cts|sh)$|(?:^|/)(?:tsconfig[^/]*|package)\.json$")
# Module specifiers name files without their extension.
RESOLVE = ("", ".ts", ".tsx", ".d.ts", ".js", ".mjs", ".json", "/index.ts", "/index.js")
TOKEN = re.compile(r"""[`'"]((?:\.\.?/)*\.?[A-Za-z0-9_@+-][A-Za-z0-9_./@+-]*)(?:\?[a-z-]+)?[`'"]""")
# An unquoted path in a shell script: `jq ... apps/web/tauri/desktop-release.json`.
SHELL_WORD = re.compile(r"(?:^|[\s=(])((?:\.\.?/)*\.?[A-Za-z0-9_@+-][A-Za-z0-9_.@+-]*/[A-Za-z0-9_./@+-]*[A-Za-z0-9_@+-])")
COMMENT = re.compile(r"^\s*(?://|/?\*|#)")
# A template literal's static directory prefix: `../fixtures/${name}.json`.
TEMPLATE_DIR = re.compile(r"`((?:\.\.?/)*[A-Za-z0-9_@+-][A-Za-z0-9_./@+-]*/)\$\{")
DIR_LIMIT = 100
DIR_BYTES = 32 << 20
# A directory holding one of these is a crate or service root, named for its
# code (a cwd to spawn, a pointer in prose), never read as a whole.
ROOT_MARKERS = ("Cargo.toml", "package.json")
# A directory named in web code brings its text (an Xcode project's files for
# scripts/ios-signing.mjs), not its images (the app icon catalog beside them);
# an image the code reads is named on its own and found as a file.
DIR_SKIP = re.compile(r"\.(?:png|jpe?g|gif|webp|icns|ico|pdf)$", re.IGNORECASE)

# Reads the scan cannot see, each a tracked file or directory: the vendored
# @ironcalc/wasm workspace package (a bun workspace member outside the trees).
EXTRA: list[str] = ["vendor/ironcalc/pkg"]


def tracked() -> list[str]:
    out = subprocess.run(["git", "-C", str(REPO), "ls-files", "-z"], capture_output=True, text=True, check=True).stdout
    return [f for f in out.split("\0") if f and (REPO / f).is_file()]


def in_trees(path: str) -> bool:
    return path.startswith(TREES) and not path.startswith(OUTSIDE_IN_TREES)


def package_root(path: str, tracked_set: set[str]) -> str:
    """The nearest directory above path with a package.json: a script's cwd."""
    d = os.path.dirname(path)
    while d and f"{d}/package.json" not in tracked_set:
        d = os.path.dirname(d)
    return d


def scan(files: list[str]) -> tuple[set[str], set[str], dict[str, int]]:
    tracked_set = set(files)
    dir_counts: dict[str, int] = {}
    for f in files:
        d = os.path.dirname(f)
        while d:
            dir_counts[d] = dir_counts.get(d, 0) + 1
            d = os.path.dirname(d)
    found_files: set[str] = set()
    found_dirs: set[str] = set()
    queue = [f for f in files if in_trees(f) and CODE.search(f)]
    scanned = set(queue)
    while queue:
        f = queue.pop()
        bases = [os.path.dirname(f), package_root(f, tracked_set)]
        shell = f.endswith(".sh")
        for line in (REPO / f).read_text(errors="replace").splitlines():
            if COMMENT.match(line):
                continue
            tokens = [m.group(1) for m in TOKEN.finditer(line)]
            tokens += [m.group(1).rstrip("/") for m in TEMPLATE_DIR.finditer(line)]
            if shell:
                tokens += [m.group(1) for m in SHELL_WORD.finditer(line)]
            for s in tokens:
                if "/" not in s:
                    continue
                relative = s.startswith(("./", "../"))
                candidates = [os.path.normpath(os.path.join(b, s)) for b in bases]
                if not relative:
                    candidates.append(os.path.normpath(s))
                # The first candidate that exists wins; one inside the trees
                # is an input already.
                for path in dict.fromkeys(candidates):
                    if path.startswith(".."):
                        continue
                    hit = next((path + x for x in RESOLVE if path + x in tracked_set), None)
                    if hit:
                        if not in_trees(hit):
                            found_files.add(hit)
                            if CODE.search(hit) and hit not in scanned:
                                scanned.add(hit)
                                queue.append(hit)
                        break
                    if path in dir_counts:
                        if not in_trees(path + "/"):
                            found_dirs.add(path)
                        break
    for e in EXTRA:
        (found_files if e in tracked_set else found_dirs).add(e)
    return found_files, found_dirs, dir_counts


def package_of(path: str) -> str:
    d = os.path.dirname(path)
    while d:
        if (REPO / d / "BUILD.bazel").exists() or (REPO / d / "BUILD").exists():
            return d
        d = os.path.dirname(d)
    return ""


def render(files: list[str], skipped: list[str]) -> str:
    by_package: dict[str, list[str]] = {}
    for f in files:
        pkg = package_of(f)
        by_package.setdefault(pkg, []).append(f[len(pkg) + 1 :] if pkg else f)
    lines = [
        '"""Files outside the web trees that web tools read, by Bazel package.',
        "",
        "Generated by tooling/bazel-experiment/js/web_inputs.py; do not edit.",
        "Each package listed calls web_inputs() in its BUILD file.",
        '"""',
        "",
        "# Directories named in web code but not inputs (crate or service roots,",
        "# or over the generator's size limits):",
        *[f"#   {d}" for d in skipped],
        "",
        "WEB_INPUTS = {",
    ]
    for pkg in sorted(by_package):
        lines.append(f'    "{pkg}": [')
        lines += [f'        "{f}",' for f in by_package[pkg]]
        lines.append("    ],")
    lines += [
        "}",
        "",
        "WEB_INPUT_TARGETS = [",
        *[f'    "//{pkg}:web_inputs",' for pkg in sorted(by_package)],
        "]",
        "",
        "def web_inputs():",
        '    """The package\'s files from WEB_INPUTS, as :web_inputs."""',
        "    native.filegroup(",
        '        name = "web_inputs",',
        "        srcs = WEB_INPUTS.get(native.package_name(), []),",
        '        visibility = ["//visibility:public"],',
        "    )",
        "",
    ]
    return "\n".join(lines)


def main() -> int:
    files = tracked()
    found_files, found_dirs, dir_counts = scan(files)
    dirs, skipped = [], []
    for d in sorted(found_dirs):
        members = [f for f in files if f.startswith(d + "/") and not DIR_SKIP.search(f)]
        size = sum((REPO / f).stat().st_size for f in members)
        root = any((REPO / d / m).exists() for m in ROOT_MARKERS) and d not in EXTRA
        (skipped if root or len(members) > DIR_LIMIT or size > DIR_BYTES else dirs).append(d)
    every = set(found_files)
    for d in dirs:
        every.update(f for f in files if f.startswith(d + "/") and not DIR_SKIP.search(f))
    text = render(sorted(every), skipped)
    if "--check" in sys.argv:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"{OUT.relative_to(REPO)} is stale: run {Path(__file__).relative_to(REPO)}", file=sys.stderr)
            return 1
        return 0
    OUT.write_text(text)
    print(f"wrote {OUT.relative_to(REPO)}: {len(every)} files ({len(found_files)} named, {len(dirs)} directories), {len(skipped)} directories skipped")
    return 0


if __name__ == "__main__":
    sys.exit(main())
