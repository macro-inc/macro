#!/usr/bin/env python3
"""Backfill postmortems/ from merged `fix` pull requests on GitHub.

Writes one file per merged PR whose title starts with `fix`, from PR metadata
only: title, merge date, scope, changed paths, and the body's sections. No
LLM calls. Existing files are skipped, so reruns only add new PRs;
`--refresh` rewrites files marked `source: backfilled` and never touches
`source: written` ones.

Raw GraphQL responses are cached per PR under the cache directory, so a
rerun fetches only PRs it has not seen. Needs an authenticated `gh`.

    python3 tooling/scripts/postmortems/backfill.py
    python3 tooling/scripts/postmortems/backfill.py --limit 20 --dry-run
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tooling" / "pii"))
import scan  # noqa: E402

OUTPUT = ROOT / "postmortems"
DEFAULT_CACHE = Path.home() / "tmp" / "postmortems-cache"
OWNER, NAME = "macro-inc", "macro"
NOT_RECORDED = "_not recorded_"
DETAIL_BATCH = 25
MAX_SECTION_LINES = 40
MAX_SECTION_CHARS = 3000
MAX_PATHS = 100

FIX_TITLE = re.compile(r"^fix\b", re.IGNORECASE)
CONVENTIONAL = re.compile(r"^fix(?:\((?P<scope>[^)]*)\))?!?\s*:\s*(?P<summary>.+)$", re.IGNORECASE)

# Body headings mapped to postmortem sections, first match wins.
SECTION_HEADINGS = {
    "symptom": ("symptom", "symptoms", "bug", "problem", "issue", "impact"),
    "root_cause": ("root cause", "cause", "why"),
    "fix": (
        "fix", "what", "changes", "summary", "how it works", "solution", "what changed",
        "what changes", "change", "key changes", "approach", "how",
    ),
    "found": ("how it was found", "how found", "detection", "repro", "reproduction"),
    "prevention": ("prevention", "tests", "testing", "test plan", "verification", "validation"),
}

# Patterns CI's PR Privacy Check rejects; a body section with one is dropped.
SUPPORT_LINK = re.compile(
    r"https?://([a-z0-9-]+\.slack\.com/(archives|client|team)|app\.slack\.com/client|"
    r"app\.intercom\.(com|io)|[a-z0-9-]+\.zendesk\.com/agent|app\.frontapp\.com|"
    r"discord\.com/channels|mail\.google\.com|app\.hubspot\.com|app\.usepylon\.com|"
    r"app\.plain\.com|app\.crisp\.chat|secure\.helpscout\.net)",
    re.IGNORECASE,
)
WORKSPACE_LINK = re.compile(
    r"https?://([a-z0-9-]+\.)?macro\.com/app/(?!tasks?/|agent/)[a-z-]+/[A-Za-z0-9-]+", re.IGNORECASE
)
MENTION = re.compile(r"(?<![\w`/.@])@([A-Za-z0-9][A-Za-z0-9-]*)(?![\w/.-])")
ALLOWED_MENTIONS = frozenset({"mention", "mentions", "coderabbitai", "dependabot", "github-actions", "copilot", "claude", "cursor"})
# The shared PII scan allows the company domain; a postmortem names no one.
COMPANY_EMAIL = re.compile(r"\b[A-Za-z0-9._%+-]+@macro\.(?:com|local)\b", re.IGNORECASE)
HTML_COMMENT = re.compile(r"<!--.*?-->", re.DOTALL)
BOT_BLOCK = re.compile(r"<!--\s*CURSOR_SUMMARY\s*-->.*?<!--\s*/CURSOR_SUMMARY\s*-->", re.DOTALL)
IMAGE = re.compile(r"!\[[^\]]*\]\([^)]*\)|<img[^>]*>|<video[^>]*>.*?</video>", re.DOTALL | re.IGNORECASE)
HEADING = re.compile(r"^#{1,4}\s+(.+?)\s*#*\s*$")
CO_AUTHOR = re.compile(r"^[A-Za-z-]+-by:.*$", re.MULTILINE)

LIST_QUERY = """
query($after: String) {
  rateLimit { remaining resetAt }
  repository(owner: "%s", name: "%s") {
    pullRequests(states: MERGED, first: 100, after: $after, orderBy: {field: CREATED_AT, direction: ASC}) {
      pageInfo { hasNextPage endCursor }
      nodes { number title mergedAt }
    }
  }
}
""" % (OWNER, NAME)

DETAIL_FIELDS = """
number title mergedAt body headRefName url
files(first: %d) { totalCount nodes { path } }
""" % MAX_PATHS


@dataclass
class Stats:
    listed: int = 0
    fix_prs: int = 0
    written: int = 0
    skipped_existing: int = 0
    skipped_handwritten: int = 0
    scrubbed: int = 0
    dropped_sections: int = 0
    dropped_bodies: int = 0
    dropped_prs: list[int] = field(default_factory=list)


def gh_graphql(query: str, variables: dict[str, str] | None = None) -> dict:
    args = ["gh", "api", "graphql", "-f", f"query={query}"]
    for key, value in (variables or {}).items():
        args += ["-f", f"{key}={value}"]
    for attempt in range(6):
        result = subprocess.run(args, capture_output=True, text=True, check=False)
        if result.returncode == 0:
            payload = json.loads(result.stdout)
            wait_for_rate_limit(payload.get("data", {}).get("rateLimit"))
            return payload["data"]
        message = result.stderr.strip()
        if "rate limit" in message.lower() or "502" in message or "504" in message or "timeout" in message.lower():
            delay = 30 * (attempt + 1)
            print(f"gh api failed ({message[:120]}); retrying in {delay}s", file=sys.stderr)
            time.sleep(delay)
            continue
        raise RuntimeError(f"gh api graphql failed: {message}")
    raise RuntimeError("gh api graphql kept failing")


def wait_for_rate_limit(rate: dict | None) -> None:
    if not rate or rate["remaining"] > 200:
        return
    reset = datetime.fromisoformat(rate["resetAt"].replace("Z", "+00:00"))
    delay = max(0.0, (reset - datetime.now(timezone.utc)).total_seconds()) + 5
    print(f"GraphQL budget low ({rate['remaining']}); sleeping {delay:.0f}s", file=sys.stderr)
    time.sleep(delay)


def list_fix_prs(cache: Path, stats: Stats) -> list[dict]:
    """Every merged PR is listed (cheap); only fix titles are kept."""
    pages = cache / "list"
    pages.mkdir(parents=True, exist_ok=True)
    found: list[dict] = []
    after = ""
    page = 0
    while True:
        data = gh_graphql(LIST_QUERY, {"after": after} if after else None)
        connection = data["repository"]["pullRequests"]
        (pages / f"{page:04d}.json").write_text(json.dumps(connection))
        for node in connection["nodes"]:
            stats.listed += 1
            if FIX_TITLE.match(node["title"].strip()):
                found.append(node)
        if not connection["pageInfo"]["hasNextPage"]:
            return found
        after = connection["pageInfo"]["endCursor"]
        page += 1


def fetch_details(numbers: list[int], cache: Path) -> dict[int, dict]:
    directory = cache / "pr"
    directory.mkdir(parents=True, exist_ok=True)
    details: dict[int, dict] = {}
    missing = []
    for number in numbers:
        path = directory / f"{number}.json"
        if path.is_file():
            details[number] = json.loads(path.read_text())
        else:
            missing.append(number)
    for start in range(0, len(missing), DETAIL_BATCH):
        batch = missing[start : start + DETAIL_BATCH]
        aliases = "\n".join(f"pr{n}: pullRequest(number: {n}) {{ {DETAIL_FIELDS} }}" for n in batch)
        query = f'{{ rateLimit {{ remaining resetAt }} repository(owner: "{OWNER}", name: "{NAME}") {{ {aliases} }} }}'
        data = gh_graphql(query)["repository"]
        for number in batch:
            node = data[f"pr{number}"]
            (directory / f"{number}.json").write_text(json.dumps(node))
            details[number] = node
        print(f"fetched {min(start + DETAIL_BATCH, len(missing))}/{len(missing)} PR details", file=sys.stderr)
    return details


def slugify(text: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")
    if len(slug) <= 50:
        return slug or "fix"
    return slug[:50].rsplit("-", 1)[0]


def parse_title(title: str) -> tuple[str, str]:
    match = CONVENTIONAL.match(title.strip())
    if not match:
        return "unknown", re.sub(r"^fix\b[:\s-]*", "", title.strip(), flags=re.IGNORECASE)
    scope = (match.group("scope") or "").strip().lower() or "repo"
    return scope, match.group("summary").strip()


def safe_path(path: str, exceptions: scan.Exceptions) -> str:
    """Percent-encode `@` in file names the PII scan reads as emails, such as patch files named after a package version."""
    return path.replace("@", "%40") if scan.scan_text(path, exceptions) else path


def owners(paths: list[str]) -> list[str]:
    """Top-level crate, service, app and package directories the PR touched."""
    names = set()
    for path in paths:
        parts = path.split("/")
        if len(parts) >= 3 and parts[0] in ("crates", "services", "apps", "packages"):
            names.add(parts[1])
            if parts[0] == "crates" and len(parts) >= 4 and not (ROOT / "crates" / parts[1] / "Cargo.toml").exists():
                names.add(parts[2])
    return sorted(names)


def severity(scope: str, paths: list[str]) -> str:
    """Heuristic from paths: CI-only, tooling/docs-only, or user-facing."""
    ci_prefixes = (".github/", "tooling/xtask/crates/xtask_workflows/", ".ci/")
    internal_prefixes = ci_prefixes + ("tooling/", "docs/", ".agents/", "infra/", "rules/", "postmortems/", "scripts/")
    if scope in ("ci", "workflows") or (paths and all(p.startswith(ci_prefixes) for p in paths)):
        return "ci"
    if paths and all(p.startswith(internal_prefixes) or is_test_path(p) or p.endswith(".md") for p in paths):
        return "internal"
    return "user-facing"


def is_test_path(path: str) -> bool:
    name = path.rsplit("/", 1)[-1]
    return (
        "/tests/" in path
        or "/__tests__/" in path
        or "/browser-test/" in path
        or name.startswith("test_")
        or re.search(r"[._-](test|spec|e2e)\.[a-z]+$", name) is not None
        or name.endswith("_test.rs")
        or name == "tests.rs"
    )


def split_sections(body: str) -> list[tuple[str, str]]:
    sections: list[tuple[str, list[str]]] = [("", [])]
    in_fence = False
    for line in body.splitlines():
        if line.lstrip().startswith(("```", "~~~")):
            in_fence = not in_fence
        heading = None if in_fence else HEADING.match(line)
        if heading:
            sections.append((heading.group(1).strip().strip("*:").strip().lower(), []))
        else:
            sections[-1][1].append(line)
    return [(name, "\n".join(lines).strip()) for name, lines in sections]


def clean_body(body: str) -> str:
    body = BOT_BLOCK.sub("", body or "")
    body = HTML_COMMENT.sub("", body)
    body = IMAGE.sub("", body)
    body = CO_AUTHOR.sub("", body)
    return body.replace("\r\n", "\n").strip()


def scrub(text: str, exceptions: scan.Exceptions) -> tuple[str, bool]:
    """Redact emails, phones and secrets the PII scan finds; replace @mentions."""
    changed = False
    for finding in scan.scan_text(text, exceptions):
        if finding.value in text:
            replacement = "user@example.com" if finding.kind == "email" else "[redacted]"
            text = text.replace(finding.value, replacement)
            changed = True

    text, count = COMPANY_EMAIL.subn("user@example.com", text)
    changed |= count > 0

    def mention(match: re.Match[str]) -> str:
        nonlocal changed
        if match.group(1).lower() in ALLOWED_MENTIONS:
            return match.group(0)
        changed = True
        return "a teammate"

    text = MENTION.sub(mention, text)
    return text, changed


def unsafe(text: str, exceptions: scan.Exceptions) -> bool:
    return bool(COMPANY_EMAIL.search(text) or scan.scan_text(text, exceptions) or SUPPORT_LINK.search(text) or WORKSPACE_LINK.search(text))


def truncate(text: str, url: str) -> str:
    lines = text.splitlines()
    clipped = "\n".join(lines[:MAX_SECTION_LINES])[:MAX_SECTION_CHARS]
    if clipped != text:
        clipped = clipped.rstrip() + f"\n\n_Truncated; see [the PR]({url})._"
    return clipped


def map_sections(body: str, url: str, exceptions: scan.Exceptions, stats: Stats, number: int) -> dict[str, str]:
    mapped: dict[str, str] = {}
    sections = split_sections(clean_body(body))
    for key, names in SECTION_HEADINGS.items():
        for name, text in sections:
            if text and name in names and key not in mapped and text not in mapped.values():
                mapped[key] = text
                break
    # A body with no headings is a plain description of the change.
    if "fix" not in mapped and sections and sections[0][1] and len(sections) == 1:
        mapped["fix"] = sections[0][1]
    out: dict[str, str] = {}
    scrubbed = dropped = False
    for key, text in mapped.items():
        text, changed = scrub(text, exceptions)
        scrubbed |= changed
        if unsafe(text, exceptions):
            dropped = True
            stats.dropped_sections += 1
            continue
        out[key] = truncate(text, url)
    if scrubbed:
        stats.scrubbed += 1
    if dropped:
        stats.dropped_bodies += 1
        stats.dropped_prs.append(number)
    return out


def yaml_list(items: list[str]) -> str:
    if not items:
        return " []"
    return "".join(f"\n  - {json.dumps(item)}" for item in items)


def render(node: dict, exceptions: scan.Exceptions, stats: Stats, with_body: bool = True) -> tuple[str, str]:
    title = node["title"].strip()
    scope, summary = parse_title(title)
    merged = node["mergedAt"][:10]
    paths = [safe_path(f["path"], exceptions) for f in node["files"]["nodes"]]
    total = node["files"]["totalCount"]
    safe_title, _ = scrub(title, exceptions)
    if unsafe(safe_title, exceptions):
        safe_title = f"fix: pull request {node['number']}"
    body = (node.get("body") or "") if with_body else ""
    sections = map_sections(body, node["url"], exceptions, stats, node["number"])
    tests = [p for p in paths if is_test_path(p)]
    prevention = sections.get("prevention")
    if not prevention and tests:
        prevention = "Tests changed in the fix:\n\n" + "\n".join(f"- `{p}`" for p in tests[:20])

    def section(key: str) -> str:
        return sections.get(key) or NOT_RECORDED

    paths_note = f"\npaths_total: {total}" if total > len(paths) else ""
    text = f"""---
pr: {node["number"]}
title: {json.dumps(safe_title)}
date: {merged}
area: {json.dumps(scope)}
crates:{yaml_list(owners(paths))}
paths:{yaml_list(paths)}{paths_note}
severity: {severity(scope, paths)}
source: backfilled
---

# {safe_title}

[#{node["number"]}]({node["url"]}), merged {merged}.

## Symptom

{section("symptom")}

## Root cause

{section("root_cause")}

## Fix

{section("fix")}

## How it was found

{section("found")}

## Prevention

{prevention or NOT_RECORDED}

## Prior art

{NOT_RECORDED}
"""
    name = f"{merged}-pr{node['number']}-{slugify(summary)}.md"
    return f"{merged[:4]}/{name}", text


def existing_files(output: Path) -> dict[int, Path]:
    found: dict[int, Path] = {}
    for path in output.glob("*/*-pr*-*.md"):
        match = re.search(r"-pr(\d+)-", path.name)
        if match:
            found[int(match.group(1))] = path
    return found


def is_backfilled(path: Path) -> bool:
    head = path.read_text(encoding="utf-8").split("\n---", 1)[0]
    return re.search(r"^source:\s*backfilled\s*$", head, re.MULTILINE) is not None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cache", type=Path, default=DEFAULT_CACHE, help="raw API response cache")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--limit", type=int, help="only the N most recent fix PRs")
    parser.add_argument("--refresh", action="store_true", help="rewrite existing backfilled files")
    parser.add_argument("--dry-run", action="store_true", help="print counts without writing")
    args = parser.parse_args(argv)

    stats = Stats()
    exceptions = scan.load_exceptions()
    prs = list_fix_prs(args.cache, stats)
    stats.fix_prs = len(prs)
    prs.sort(key=lambda node: node["number"], reverse=True)
    if args.limit:
        prs = prs[: args.limit]
    existing = existing_files(args.output)
    todo = []
    for node in prs:
        path = existing.get(node["number"])
        if path is None:
            todo.append(node["number"])
        elif not is_backfilled(path):
            stats.skipped_handwritten += 1
        elif args.refresh:
            todo.append(node["number"])
        else:
            stats.skipped_existing += 1

    details = fetch_details(todo, args.cache)
    for number in todo:
        relative, text = render(details[number], exceptions, stats)
        if unsafe(text, exceptions):
            # Last resort: keep the frontmatter, drop the whole body.
            relative, text = render(details[number], exceptions, stats, with_body=False)
            stats.dropped_bodies += 1
        stats.written += 1
        if args.dry_run:
            continue
        old = existing.get(number)
        if old is not None:
            old.unlink()
        target = args.output / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    print(
        json.dumps(
            {
                "merged_prs_listed": stats.listed,
                "fix_prs": stats.fix_prs,
                "written": stats.written,
                "skipped_existing": stats.skipped_existing,
                "skipped_written_by_hand": stats.skipped_handwritten,
                "bodies_scrubbed": stats.scrubbed,
                "bodies_with_dropped_sections": stats.dropped_bodies,
                "sections_dropped": stats.dropped_sections,
                "dry_run": args.dry_run,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
