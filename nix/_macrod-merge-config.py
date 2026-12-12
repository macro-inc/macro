#!/usr/bin/env python3
"""Merge declarative Nix macrod settings into macrod.toml without touching [credentials].

Everything rendered by Nix lives in the world-readable /nix/store, so pairing
credentials must stay strictly outside Nix and on disk with 0600 permissions.
"""

from __future__ import annotations

import copy
import datetime
import errno
import math
import os
import re
import stat
import sys
import tempfile
import tomllib
from pathlib import Path
from typing import Any

BARE_KEY_RE = re.compile(r"^[A-Za-z0-9_-]+$")


class ConfigError(Exception):
    """User-facing error reported cleanly on stderr without a traceback."""


def format_toml_string(value: str) -> str:
    """Serialize a Python str as a TOML 1.0 basic string (escaping 0x00-0x1F and 0x7F)."""
    out: list[str] = ['"']
    for ch in value:
        code = ord(ch)
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\b":
            out.append("\\b")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\f":
            out.append("\\f")
        elif ch == "\r":
            out.append("\\r")
        elif code < 0x20 or code == 0x7F:
            out.append(f"\\u{code:04x}")
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def format_key(key: str) -> str:
    if BARE_KEY_RE.match(key):
        return key
    return format_toml_string(key)


def format_value(value: Any) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ConfigError(f"non-finite float cannot be serialized to TOML: {value!r}")
        return repr(value)
    if isinstance(value, str):
        return format_toml_string(value)
    if isinstance(value, (datetime.datetime, datetime.date, datetime.time)):
        return value.isoformat()
    if isinstance(value, list):
        return "[" + ", ".join(format_value(item) for item in value) + "]"
    if isinstance(value, dict):
        items = ", ".join(f"{format_key(k)} = {format_value(v)}" for k, v in value.items())
        return "{ " + items + " }"
    raise ConfigError(f"unsupported TOML value type: {type(value).__name__}")


def render_table(lines: list[str], data: dict[str, Any], prefix: list[str]) -> None:
    scalars: list[tuple[str, Any]] = []
    tables: list[tuple[str, dict[str, Any]]] = []

    for key, value in data.items():
        if isinstance(value, dict):
            tables.append((key, value))
        else:
            scalars.append((key, value))

    if prefix and (scalars or not tables):
        header = ".".join(format_key(part) for part in prefix)
        lines.append(f"[{header}]")

    for key, value in scalars:
        lines.append(f"{format_key(key)} = {format_value(value)}")

    for key, subtable in tables:
        if lines and lines[-1] != "":
            lines.append("")
        render_table(lines, subtable, prefix + [key])


def dump_toml(data: dict[str, Any]) -> str:
    lines: list[str] = []
    render_table(lines, data, [])
    return "\n".join(lines).rstrip("\n") + "\n"


def find_forbidden_secret(obj: Any, path: str = "") -> str | None:
    """Recursively reject any `credentials` key or `mhns_` bearer token in declarative config."""
    if isinstance(obj, dict):
        for key, value in obj.items():
            child_path = f"{path}.{key}" if path else str(key)
            if key == "credentials":
                return f"forbidden key `{child_path}`"
            if isinstance(key, str) and "mhns_" in key:
                return f"forbidden harness token in key `{child_path}`"
            found = find_forbidden_secret(value, child_path)
            if found is not None:
                return found
    elif isinstance(obj, list):
        for idx, item in enumerate(obj):
            child_path = f"{path}[{idx}]"
            found = find_forbidden_secret(item, child_path)
            if found is not None:
                return found
    elif isinstance(obj, str) and "mhns_" in obj:
        return f"forbidden harness token in `{path or '<root>'}`"
    return None


def deep_merge(base: dict[str, Any], overlay: dict[str, Any]) -> dict[str, Any]:
    result = copy.deepcopy(base)
    for key, value in overlay.items():
        if isinstance(value, dict) and isinstance(result.get(key), dict):
            result[key] = deep_merge(result[key], value)
        else:
            result[key] = copy.deepcopy(value)
    return result


def private_dirs_for_target(target_path: Path) -> list[Path]:
    """Return the macrod private directories to create/harden for `target_path`."""
    parent = target_path.parent
    if parent.name == "profiles" and parent.parent.name == ".macrod":
        return [parent.parent, parent]
    return [parent]


def verify_existing_private_dirs(dirs: list[Path]) -> None:
    """Reject any already-existing private directory that is a symlink, non-dir, or wrong UID."""
    euid = os.geteuid()
    for directory in dirs:
        try:
            st = os.lstat(directory)
        except FileNotFoundError:
            continue
        if stat.S_ISLNK(st.st_mode):
            raise ConfigError(f"refusing symlinked config directory: {directory}")
        if not stat.S_ISDIR(st.st_mode):
            raise ConfigError(f"refusing non-directory config path: {directory}")
        if st.st_uid != euid:
            raise ConfigError(
                f"refusing config directory owned by uid {st.st_uid} (expected {euid}): {directory}"
            )


def ensure_private_dirs(dirs: list[Path]) -> None:
    """Create and harden each private directory to 0700 via an O_NOFOLLOW directory fd."""
    euid = os.geteuid()
    anchor = dirs[0].parent
    if not anchor.exists():
        anchor.mkdir(parents=True, exist_ok=True)

    for directory in dirs:
        try:
            os.mkdir(directory, 0o700)
        except FileExistsError:
            pass

        flags = os.O_RDONLY | os.O_DIRECTORY | getattr(os, "O_NOFOLLOW", 0)
        try:
            fd = os.open(directory, flags)
        except OSError as exc:
            if exc.errno in (errno.ELOOP, errno.ENOTDIR):
                raise ConfigError(f"refusing symlink or non-directory: {directory}") from exc
            raise ConfigError(f"could not open config directory {directory}: {exc}") from exc

        try:
            st = os.fstat(fd)
            if not stat.S_ISDIR(st.st_mode):
                raise ConfigError(f"refusing non-directory: {directory}")
            if st.st_uid != euid:
                raise ConfigError(
                    f"refusing config directory owned by uid {st.st_uid} (expected {euid}): {directory}"
                )
            os.fchmod(fd, 0o700)
        except OSError as exc:
            raise ConfigError(f"could not harden config directory {directory}: {exc}") from exc
        finally:
            os.close(fd)


def read_existing_target(target_path: Path) -> tuple[bool, dict[str, Any]]:
    """Safely read an existing regular owner-owned TOML config without following symlinks."""
    euid = os.geteuid()
    try:
        lst = os.lstat(target_path)
    except FileNotFoundError:
        return False, {}

    if stat.S_ISLNK(lst.st_mode):
        raise ConfigError(f"refusing to read or overwrite symlink: {target_path}")
    if not stat.S_ISREG(lst.st_mode):
        raise ConfigError(f"refusing non-regular file: {target_path}")
    if lst.st_uid != euid:
        raise ConfigError(
            f"refusing config file owned by uid {lst.st_uid} (expected {euid}): {target_path}"
        )

    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    try:
        fd = os.open(target_path, flags)
    except OSError as exc:
        if exc.errno == errno.ELOOP:
            raise ConfigError(f"refusing to follow symlink: {target_path}") from exc
        raise ConfigError(f"could not open existing config {target_path}: {exc}") from exc

    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise ConfigError(f"refusing non-regular file: {target_path}")
        if st.st_uid != euid:
            raise ConfigError(
                f"refusing config file owned by uid {st.st_uid} (expected {euid}): {target_path}"
            )
        with os.fdopen(fd, "rb") as handle:
            fd = -1
            raw = handle.read()
    finally:
        if fd >= 0:
            os.close(fd)

    try:
        parsed = tomllib.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as exc:
        raise ConfigError(f"existing config at {target_path} is not valid TOML: {exc}") from exc

    return True, parsed


def atomic_write_private(target: Path, content: str) -> None:
    """Atomically write `content` to `target` with 0600 permissions set on the temp fd."""
    encoded = content.encode("utf-8")
    fd, tmp_name = tempfile.mkstemp(prefix=f".{target.name}.", suffix=".tmp", dir=str(target.parent))
    try:
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "wb") as handle:
            fd = -1
            handle.write(encoded)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp_name, target)
    except BaseException:
        if fd >= 0:
            try:
                os.close(fd)
            except OSError:
                pass
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        raise


def is_paired_config(target_path: Path) -> bool:
    """Return True iff `target_path` is a valid owner-owned config containing pairing credentials."""
    dirs = private_dirs_for_target(target_path)
    verify_existing_private_dirs(dirs)
    exists, existing = read_existing_target(target_path)
    if not exists:
        return False
    credentials = existing.get("credentials")
    if not isinstance(credentials, dict):
        return False
    token = credentials.get("token")
    harness_id = credentials.get("harness_id")
    return (
        isinstance(token, str)
        and token.startswith("mhns_")
        and len(token) > len("mhns_")
        and isinstance(harness_id, str)
        and bool(harness_id)
    )


def merge_config(declarative_path: Path, target_path: Path) -> int:
    try:
        with declarative_path.open("rb") as handle:
            declarative = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as exc:
        raise ConfigError(f"could not read declarative config {declarative_path}: {exc}") from exc

    secret_violation = find_forbidden_secret(declarative)
    if secret_violation is not None:
        raise ConfigError(
            f"refusing to apply declarative config with {secret_violation}; "
            "pairing credentials must never enter /nix/store"
        )

    private_dirs = private_dirs_for_target(target_path)
    verify_existing_private_dirs(private_dirs)

    target_exists, existing = read_existing_target(target_path)

    merged = deep_merge(existing, declarative)

    # Always restore existing [credentials] verbatim if present on disk.
    if "credentials" in existing:
        merged["credentials"] = copy.deepcopy(existing["credentials"])

    # Do not create a brand-new config file lacking the required [workspace].path;
    # leave initialization to interactive `macrod` Quickstart or `macrod service --workspace`.
    workspace = merged.get("workspace")
    has_workspace_path = isinstance(workspace, dict) and bool(workspace.get("path"))
    if not target_exists and not has_workspace_path:
        return 0

    rendered = dump_toml(merged)
    try:
        reparsed = tomllib.loads(rendered)
    except tomllib.TOMLDecodeError as exc:
        raise ConfigError(f"internal error: rendered TOML failed to parse: {exc}") from exc
    if reparsed != merged:
        raise ConfigError("internal error: rendered TOML failed round-trip check")

    ensure_private_dirs(private_dirs)
    atomic_write_private(target_path, rendered)
    return 0


def main(argv: list[str]) -> int:
    try:
        if len(argv) == 3 and argv[1] == "--check-paired":
            return 0 if is_paired_config(Path(argv[2])) else 1
        if len(argv) == 3:
            return merge_config(Path(argv[1]), Path(argv[2]))
    except ConfigError as exc:
        sys.stderr.write(f"macrod: {exc}\n")
        return 1

    sys.stderr.write(
        f"usage: {argv[0]} <declarative.toml> <target.toml>\n"
        f"       {argv[0]} --check-paired <target.toml>\n"
    )
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
