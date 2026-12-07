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

EPHEMERAL_FIRST, EPHEMERAL_LAST = 32768, 60999
SKIP_DIRS = {".git", "node_modules", "target", "vendor", ".direnv", "dist", "result"}
COMPOSE_NAME = re.compile(r"^(?:.*[.-])?compose(?:[.-].*)?\.ya?ml$")
# `${VAR:-N}` and `${VAR-N}` publish N unless the variable is set; any other
# interpolation is unknown here (`V`), so a host port written that way is skipped.
DEFAULTED = re.compile(r"\$\{\w+:?-(\d+)\}")
INTERPOLATED = re.compile(r"\$\{[^}]*\}")
COMMENT = re.compile(r"(?:^|\s+)#.*$")
SHORT_ENTRY = re.compile(r"^(?:.*:)?(\d+)(?:-(\d+))?:(?:\d+|V)(?:-\d+)?(?:/\w+)?$")
PUBLISHED = re.compile(r"(?:^|[{,\s])[\"']?published[\"']?:\s*[\"']?(\d+)(?:-(\d+))?[\"']?")
PORTS_KEY = re.compile(r"^(\s*)[\"']?ports[\"']?:\s*(.*)$")


def compose_files() -> list[Path]:
    found = []
    for directory, subdirs, names in os.walk("."):
        subdirs[:] = sorted(d for d in subdirs if d not in SKIP_DIRS)
        found.extend(Path(directory, name) for name in sorted(names) if COMPOSE_NAME.match(name))
    return found


def normalize(text: str) -> str:
    return INTERPOLATED.sub("V", DEFAULTED.sub(r"\1", COMMENT.sub("", text))).strip()


def host_ports(entry: str) -> list[tuple[int, int]]:
    """The fixed host port ranges one `ports` entry publishes, short or long syntax."""
    entry = entry.strip().removeprefix("-").strip()
    ranges = [match.groups() for match in PUBLISHED.finditer(entry)]
    short = SHORT_ENTRY.match(entry.strip("\"'"))
    if short:
        ranges.append(short.groups())
    return [(int(first), int(last or first)) for first, last in ranges]


def findings(path: Path) -> list[str]:
    out = []
    block: int | None = None
    flow: list[str] | None = None
    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = normalize(raw)
        indent = len(raw) - len(raw.lstrip())
        entries: list[str] = []
        key = PORTS_KEY.match(raw)
        if flow is not None:
            flow.append(line)
            if "]" in line:
                entries, flow = re.split(r",(?![^{]*})", " ".join(flow).strip("[] ")), None
        elif key:
            rest = normalize(key.group(2))
            block = None
            if rest.startswith("[") and "]" not in rest:
                flow = [rest]
            elif rest.startswith("["):
                entries = re.split(r",(?![^{]*})", rest.strip("[] "))
            elif not rest:
                block = len(key.group(1))
        elif block is not None and line:
            if indent > block or (indent == block and line.startswith("-")):
                entries = [line]
            else:
                block = None
        for first, last in (port for entry in entries for port in host_ports(entry)):
            if first <= EPHEMERAL_LAST and last >= EPHEMERAL_FIRST:
                shown = first if first == last else f"range {first}-{last}"
                out.append(
                    f"{path.as_posix().removeprefix('./')}:{number}: host port {shown} is in Linux's ephemeral "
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
