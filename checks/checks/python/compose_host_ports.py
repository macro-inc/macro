"""Compose files publish fixed host ports only below Linux's ephemeral range.

Linux hands out outbound source ports from 32768-60999 by default
(`net.ipv4.ip_local_port_range`). A Compose service that publishes a fixed host
port inside that range fails to start, intermittently, whenever any socket on
the machine (a CI service container, sccache, cargo) happens to hold that port
as its source port: `failed to bind host port ...: address already in use`.
Publish fixed ports below 32768, or leave the host port empty
(`127.0.0.1::4566`) and read the one Docker picks with `docker compose port`.
Named local stacks take 20000-31999 (`xtask_ports`), so keep fixed ports clear
of their windows too.
"""

import os
import re
import sys
from pathlib import Path

EPHEMERAL = range(32768, 61000)
SKIP_DIRS = {".git", "node_modules", "target", "vendor", ".direnv", "dist", "result"}
COMPOSE_NAME = re.compile(r"^(?:.*[.-])?compose(?:[.-].*)?\.ya?ml$")
# A `${VAR:-default}` host port publishes its default unless the variable is set.
DEFAULTED = re.compile(r"\$\{\w+:-(\d+)\}")
HOST_PORT = r"(\d+)(?:-(\d+))?"
SHORT_ENTRY = re.compile(rf"^(?:\[?[\w.:]*\]?:)?{HOST_PORT}:\d+(?:-\d+)?(?:/\w+)?$")
PUBLISHED = re.compile(rf"^\s*-?\s*published:\s*[\"']?{HOST_PORT}[\"']?\s*(?:#.*)?$")
PORTS_KEY = re.compile(r"^(\s*)ports:\s*(.*)$")


def compose_files() -> list[Path]:
    found = []
    for directory, subdirs, names in os.walk("."):
        subdirs[:] = sorted(d for d in subdirs if d not in SKIP_DIRS)
        found.extend(Path(directory, name) for name in sorted(names) if COMPOSE_NAME.match(name))
    return found


def host_ports(entry: str) -> list[int]:
    """The fixed host ports a short-syntax `ports` entry publishes."""
    entry = DEFAULTED.sub(r"\1", entry.split(" #", 1)[0].strip().strip("\"'"))
    # Strip a host IP so `127.0.0.1:35456:4566` and `35456:4566` read the same.
    parts = entry.rsplit(":", 2)
    if len(parts) == 3:
        entry = f"{parts[1]}:{parts[2]}"
    match = SHORT_ENTRY.match(entry)
    if not match:
        return []
    return [int(port) for port in match.groups() if port]


def findings(path: Path) -> list[str]:
    lines = path.read_text(encoding="utf-8").splitlines()
    out = []
    in_ports: int | None = None
    for number, line in enumerate(lines, 1):
        entries: list[str] = []
        key = PORTS_KEY.match(line)
        if key:
            indent, rest = key.groups()
            in_ports = None
            if rest.startswith("["):
                entries = [part for part in rest.strip("[] ").split(",") if part.strip()]
            elif not rest:
                in_ports = len(indent)
        elif in_ports is not None:
            stripped = line.strip()
            indent = len(line) - len(line.lstrip())
            if not stripped or stripped.startswith("#"):
                pass
            elif indent > in_ports or (indent == in_ports and stripped.startswith("-")):
                if stripped.startswith("-"):
                    entries = [stripped[1:]]
            else:
                in_ports = None
        published = PUBLISHED.match(DEFAULTED.sub(r"\1", line))
        ports = [port for entry in entries for port in host_ports(entry)]
        if published:
            ports.extend(int(port) for port in published.groups() if port)
        for port in ports:
            if port in EPHEMERAL:
                out.append(
                    f"{path.as_posix().removeprefix('./')}:{number}: host port {port} is in Linux's ephemeral "
                    "range 32768-60999, so an outbound connection can hold it; publish a port below 32768 "
                    "(clear of the 20000-31999 local stack windows) or let Docker pick one"
                )
    return out


def main() -> int:
    problems = [problem for path in compose_files() for problem in findings(path)]
    for problem in problems:
        print(problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
