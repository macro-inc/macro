"""No `pull_request_target` workflow checks out PR code or builds anything.

A `pull_request_target` run has the base repository's secrets and a write
token, even for a fork's PR. Checking out the PR's head (or merge) and running
it, or running `cargo` or a `nix` build, hands those to whoever opened the PR:
a build script or `build.rs` runs their code. The connector service's
credentials make that the worst case, but it holds for every workflow.

So a workflow triggered by `pull_request_target` may only read the event and
call the API, as `ci-gate-fork`, `ci-gate-label`, `cla` and
`release-label-check` do (their zizmor exceptions: `.github/zizmor.yml`). This
check fails when one, or a local reusable workflow or composite action it uses:

- passes `actions/checkout` a `ref` or `repository` naming the PR (head, merge
  or `refs/pull/`);
- fetches or checks out the PR in a script (`gh pr checkout`, `refs/pull/`,
  a `git` command on the head ref or sha);
- runs `cargo` or a `nix` build, develop, run or shell.

The workflows are generated YAML (`cargo x workflows`); the check reads them as
text, standard library only, line by line.
"""

import re
import sys
from pathlib import Path

WORKFLOWS = Path(".github/workflows")

# A checkout `ref`/`repository` value that names the PR rather than the base.
PR_REF = re.compile(r"head|merge|refs/pull|pull_request\.number|event\.number", re.IGNORECASE)
# Script lines that fetch or check out the PR's code.
PR_FETCH = [
    re.compile(r"\bgh\s+pr\s+checkout\b"),
    re.compile(r"refs/pull/|\bpull/\$|\bpull/\d"),
    re.compile(
        r"\bgit\b.*\b(fetch|checkout|switch|worktree|reset|pull|clone)\b.*"
        r"(head[._]?(sha|ref)|head_ref|HEAD_(SHA|REF)|merge_commit_sha)",
        re.IGNORECASE,
    ),
]
# Builds that run code from the tree.
BUILD = [
    re.compile(r"(?<![\w/-])cargo\s+[a-z]"),
    re.compile(r"(?<![\w/-])nix\s+(build|develop|run|shell)\b"),
    re.compile(r"(?<![\w/-])nix-(build|shell)\b"),
]

LOCAL_USES = re.compile(r"^\s*(?:-\s+)?uses:\s*['\"]?(\./[^'\"\s@]+)")


def code_lines(text: str) -> list[tuple[int, str]]:
    """Numbered lines, without YAML comment lines (the generated header names cargo)."""
    return [
        (number, line)
        for number, line in enumerate(text.splitlines(), start=1)
        if not line.lstrip().startswith("#")
    ]


def triggered_by_pull_request_target(text: str) -> bool:
    """Whether the workflow's top-level `on:` lists `pull_request_target`."""
    lines = text.splitlines()
    for index, line in enumerate(lines):
        match = re.match(r"^(?:on|\"on\"|'on'):(.*)$", line)
        if not match:
            continue
        if "pull_request_target" in match.group(1):
            return True
        for child in lines[index + 1 :]:
            if child.strip() and not child.startswith((" ", "\t", "#")):
                break
            if re.match(r"^\s+(?:-\s+)?pull_request_target\s*:?\s*$", child):
                return True
        return False
    return False


def list_items(lines: list[str]) -> list[tuple[int, list[str]]]:
    """Each YAML list item (`- ...`) with the lines nested under it."""
    items = []
    for start, line in enumerate(lines):
        match = re.match(r"^(\s*)-\s", line)
        if not match:
            continue
        indent = len(match.group(1))
        block = [line]
        for child in lines[start + 1 :]:
            if child.strip() and len(child) - len(child.lstrip()) <= indent:
                break
            block.append(child)
        items.append((start + 1, block))
    return items


def checkout_findings(text: str) -> list[tuple[int, str]]:
    findings = []
    for number, block in list_items(text.splitlines()):
        if not any(re.search(r"uses:\s*['\"]?actions/checkout@", line) for line in block):
            continue
        for line in block:
            match = re.match(r"^\s*(ref|repository):\s*(.+)$", line)
            if match and PR_REF.search(match.group(2)):
                findings.append((number, f"checks out the PR (`{match.group(1)}: {match.group(2).strip()}`)"))
    return findings


def script_findings(text: str) -> list[tuple[int, str]]:
    findings = []
    for number, line in code_lines(text):
        if any(pattern.search(line) for pattern in PR_FETCH):
            findings.append((number, f"fetches or checks out the PR: `{line.strip()}`"))
        elif any(pattern.search(line) for pattern in BUILD):
            findings.append((number, f"builds code: `{line.strip()}`"))
    return findings


def local_target(reference: str) -> Path | None:
    """The file a local `uses: ./...` reference runs, if it exists."""
    path = Path(reference)
    if path.suffix in (".yml", ".yaml"):
        return path if path.is_file() else None
    for name in ("action.yml", "action.yaml"):
        if (path / name).is_file():
            return path / name
    return None


def check(path: Path, seen: set[Path]) -> list[str]:
    """Findings in `path` and every local workflow or action it uses."""
    if path in seen:
        return []
    seen.add(path)
    text = path.read_text(encoding="utf-8")
    errors = [
        f"{path}:{number}: pull_request_target workflow {message}"
        for number, message in checkout_findings(text) + script_findings(text)
    ]
    for _, line in code_lines(text):
        match = LOCAL_USES.match(line)
        if match:
            target = local_target(match.group(1))
            if target is not None:
                errors.extend(check(target, seen))
    return errors


def main() -> int:
    errors = []
    for path in sorted(WORKFLOWS.glob("*.y*ml")):
        if triggered_by_pull_request_target(path.read_text(encoding="utf-8")):
            errors.extend(check(path, set()))
    for error in errors:
        print(error)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
