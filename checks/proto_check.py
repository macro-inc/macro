"""Validate Macro `.proto` files with `buf` (schema build, formatting, and lint).

Every non-vendored `.proto` file in the repository is validated against the root
`buf.yaml`:

1. `buf build` compiles the module root to catch syntax errors, broken imports,
   unknown types, and duplicate field numbers.
2. `buf format -d --exit-code` enforces canonical formatting (`--fix` formats
   in place via `buf format -w`).
3. `buf lint` enforces `STANDARD` protobuf conventions tuned in `buf.yaml` for
   Macro's `proto/<package>/v<N>/*.proto` layout.

Third-party vendored protos listed in `EXCLUDED_PROTO_PREFIXES` are skipped
during discovery and explicitly excluded via `--exclude-path` whenever a proto
root is an ancestor of a vendored tree, so upstream schemas keep their original
layout and formatting. Exits 0 cleanly when no non-vendored `.proto` files exist.

Run from the repository root (inside `nix develop` or `nix develop .#proto-lint`):
    python3 checks/proto_check.py [paths...]
    python3 checks/proto_check.py --fix [paths...]
"""

import argparse
import posixpath
import shutil
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path, PurePosixPath

# Third-party upstream protos vendored into WhatsApp crates; their package
# names, proto2 syntax, and upstream formatting must stay intact.
EXCLUDED_PROTO_PREFIXES: dict[str, str] = {
    "crates/comms/whatsapp/whatsmeow_proto/proto/": "vendored upstream WhatsApp/Instamadillo protos",
    "crates/comms/whatsapp/whatsmeow_signal/proto/": "vendored upstream libsignal protos",
}

BUF_CONFIG = Path("buf.yaml")


def is_excluded(rel_path: str) -> bool:
    """Return True when `rel_path` belongs to a vendored third-party proto tree."""
    return any(rel_path.startswith(prefix) for prefix in EXCLUDED_PROTO_PREFIXES)


def normalize_rel_path(path_str: str) -> str:
    """Normalize a repo-relative or absolute path under CWD to clean POSIX form."""
    cwd = Path.cwd().resolve()
    raw = Path(path_str)
    resolved = (raw if raw.is_absolute() else (cwd / raw)).resolve()
    try:
        return resolved.relative_to(cwd).as_posix()
    except ValueError:
        return posixpath.normpath(PurePosixPath(raw.as_posix()).as_posix())


def discover_proto_files(paths: Sequence[str] | None = None) -> list[str]:
    """Return sorted non-vendored `.proto` paths (tracked + untracked, non-ignored).

    Raises `FileNotFoundError` if an explicit CLI path does not exist.
    """
    if paths:
        candidates: list[str] = []
        for raw in paths:
            rel = normalize_rel_path(raw)
            path = Path(rel)
            if not path.exists():
                raise FileNotFoundError(raw)
            if path.is_dir():
                for child in sorted(path.rglob("*.proto")):
                    candidates.append(normalize_rel_path(child.as_posix()))
            elif path.is_file() and rel.endswith(".proto"):
                candidates.append(rel)
    else:
        out = subprocess.run(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "*.proto"],
            capture_output=True,
            check=True,
        ).stdout.decode()
        candidates = [
            rel
            for rel in out.split("\0")
            if rel and Path(rel).is_file()
        ]

    return sorted({rel for rel in candidates if not is_excluded(rel)})


def proto_root_for(rel_path: str) -> str:
    """Return the module root directory for a `.proto` file.

    Macro crates place schemas under `<crate>/proto/<package>/v<N>/*.proto`, so
    the rightmost `proto` ancestor directory is the buf module root. Files
    outside any `proto/` directory fall back to their parent directory so `buf`
    still validates them and flags directory/package mismatches.
    """
    parent = PurePosixPath(rel_path).parent
    parts = parent.parts
    for index in range(len(parts) - 1, -1, -1):
        if parts[index] == "proto":
            return PurePosixPath(*parts[: index + 1]).as_posix()
    return parent.as_posix() if parts else "."


def group_proto_roots(files: Sequence[str]) -> list[str]:
    """Return deduplicated, sorted buf module roots covering `files`."""
    return sorted({proto_root_for(rel) for rel in files})


def exclude_path_args(root: str) -> list[str]:
    """Return `--exclude-path` flags for any vendored proto tree under `root`.

    Guards against a `.proto` placed in an ancestor of a vendored directory
    (e.g. `.`, `crates/`, `crates/comms/whatsapp/`), ensuring `buf build`,
    `buf lint`, and `buf format -w` never inspect or mutate vendored protos.
    """
    root_path = Path(root)
    args: list[str] = []
    for prefix in sorted(EXCLUDED_PROTO_PREFIXES):
        trimmed = prefix.rstrip("/")
        if root == ".":
            rel = trimmed
        elif trimmed.startswith(f"{root}/"):
            rel = trimmed[len(root) + 1 :]
        else:
            continue
        if (root_path / rel).exists():
            args.extend(["--exclude-path", rel])
    return args


def run_buf(args: Sequence[str], *, cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
    """Run a `buf` command and capture combined stdout/stderr."""
    return subprocess.run(
        args,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )


def check_root(buf: str, config: Path, root: str) -> tuple[bool, list[str]]:
    """Run build, format, and lint checks for one proto module root."""
    findings: list[str] = []
    root_dir = Path(root)
    config_abs = str(config.resolve())
    excludes = exclude_path_args(root)

    # Run build, format, and lint with cwd at the crate's `proto/` root while
    # pointing `--config` at the repo-root `buf.yaml`, so `buf` v2 treats each
    # crate's `proto/` directory as its own module root (matching
    # `macro_rpc_build`) without requiring every crate to be listed manually in
    # `buf.yaml`.
    build = run_buf([buf, "build", "--config", config_abs, *excludes], cwd=root_dir)
    if build.returncode != 0:
        detail = build.stdout.strip()
        message = f"{root}: proto schema validation failed (buf build)"
        if detail:
            message = f"{message}\n{detail}"
        findings.append(message)
        return False, findings

    fmt = run_buf(
        [buf, "format", "-d", "--exit-code", "--config", config_abs, *excludes],
        cwd=root_dir,
    )
    if fmt.returncode != 0:
        detail = fmt.stdout.rstrip()
        message = f"{root}: unformatted .proto files (fix: just proto-fmt)"
        if detail:
            message = f"{message}\n{detail}"
        findings.append(message)

    lint = run_buf([buf, "lint", "--config", config_abs, *excludes], cwd=root_dir)
    if lint.returncode != 0:
        detail = lint.stdout.strip()
        message = f"{root}: proto lint failed (see buf.yaml)"
        if detail:
            message = f"{message}\n{detail}"
        findings.append(message)

    return not findings, findings


def format_roots(buf: str, config: Path, roots: Sequence[str]) -> int:
    """Format all `.proto` files under `roots` in place with `buf format -w`."""
    config_abs = str(config.resolve())
    failed = False
    for root in roots:
        excludes = exclude_path_args(root)
        result = run_buf(
            [buf, "format", "-w", "--config", config_abs, *excludes],
            cwd=Path(root),
        )
        if result.returncode != 0:
            print(f"{root}: proto format failed", file=sys.stderr)
            if result.stdout:
                print(result.stdout, end="", file=sys.stderr)
            failed = True
    return 1 if failed else 0


def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Format, lint, and validate Macro .proto files with buf."
    )
    parser.add_argument(
        "--fix",
        action="store_true",
        help="Format discovered .proto files in place with `buf format -w`.",
    )
    parser.add_argument(
        "paths",
        nargs="*",
        help="Optional .proto files or directories to scope validation to.",
    )
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    args = parse_args(argv)
    try:
        files = discover_proto_files(args.paths or None)
    except FileNotFoundError as exc:
        print(f"error: path not found: {exc}", file=sys.stderr)
        return 1

    if not files:
        return 0

    buf = shutil.which("buf")
    if buf is None:
        print(
            "error: 'buf' not found on PATH; enter 'nix develop' or 'nix develop .#proto-lint'",
            file=sys.stderr,
        )
        return 1

    if not BUF_CONFIG.is_file():
        print(f"error: {BUF_CONFIG} not found at repository root", file=sys.stderr)
        return 1

    roots = group_proto_roots(files)
    if args.fix:
        return format_roots(buf, BUF_CONFIG, roots)

    failed = False
    for root in roots:
        ok, findings = check_root(buf, BUF_CONFIG, root)
        if not ok:
            failed = True
            for finding in findings:
                print(finding)

    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
