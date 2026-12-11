"""Every `@experimental <flag>` JSDoc tag in packages/sdk names a declared flag.

SDK methods, classes, properties, and types that sit behind a feature flag carry
`@experimental <feature-flag-name>` in their JSDoc comment so consumers and
agents know the API may not appear in the frontend or be generally available
yet. Every flag named there must be a single valid kebab-case key declared in
the repository's `feature-flags.json` (the single source of truth shared by
PostHog, flagPig, web, and Rust services).

Removing or renaming a flag in `feature-flags.json` without updating the SDK's
`@experimental` annotations fails this check immediately.

Run: `python3 checks/checks/python/sdk_experimental_flags.py`.
"""

import json
import re
import sys
from pathlib import Path

DECLARATIONS = Path("feature-flags.json")
SDK_SRC = Path("packages/sdk/src")

# Matches feature-flags.json's own kebab-case key rule (feature_flags_core/build.rs).
FLAG_KEY_RE = re.compile(r"^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$")
TAG_LINE_RE = re.compile(r"^\s*(?:\*\s*)?@experimental(?=$|\s)(.*)$")
ANY_TAG_LINE_RE = re.compile(r"^\s*(?:\*\s*)?@[a-zA-Z]")
JSDOC_LINE_PREFIX_RE = re.compile(r"^\s*(?:\*\s?)?")


def is_sdk_source(path: Path) -> bool:
    name = path.name
    if not name.endswith(".ts"):
        return False
    if name.endswith(".test.ts") or name.endswith(".spec.ts"):
        return False
    if "__tests__" in path.parts:
        return False
    return True


def iter_jsdoc_blocks(source: str) -> list[tuple[int, str]]:
    """Return `(start_line_1based, inner_body)` for each `/** ... */` comment.

    Skips single/double-quoted strings, template literal text (while scanning
    inside `${...}` expressions), line comments, and regular `/* ... */`
    comments so mentions of `@experimental` inside strings or prose outside
    JSDoc comments are never misread as JSDoc tags.
    """
    blocks: list[tuple[int, str]] = []
    n = len(source)
    i = 0
    line = 1
    # Stack of brace depths for active template literal `${...}` interpolations.
    template_braces: list[int] = []

    while i < n:
        ch = source[i]
        if ch == "\n":
            line += 1
            i += 1
            continue

        # Line comment
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            i += 2
            while i < n and source[i] != "\n":
                i += 1
            continue

        # Block / JSDoc comment
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            is_jsdoc = i + 2 < n and source[i + 2] == "*" and not (
                i + 3 < n and source[i + 3] == "/"
            )
            start_line = line
            body_start = i + 3 if is_jsdoc else i + 2
            i += 2
            while i + 1 < n and not (source[i] == "*" and source[i + 1] == "/"):
                if source[i] == "\n":
                    line += 1
                i += 1
            body_end = i
            if i + 1 < n:
                i += 2
            else:
                i = n
            if is_jsdoc:
                blocks.append((start_line, source[body_start:body_end]))
            continue

        # Single or double quoted string
        if ch in ("'", '"'):
            quote = ch
            i += 1
            while i < n:
                c = source[i]
                if c == "\\":
                    if i + 1 < n and source[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if c == "\n":
                    line += 1
                    i += 1
                    break
                i += 1
                if c == quote:
                    break
            continue

        # Template literal
        if ch == "`":
            i += 1
            while i < n:
                c = source[i]
                if c == "\\":
                    if i + 1 < n and source[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if c == "\n":
                    line += 1
                    i += 1
                    continue
                if c == "`":
                    i += 1
                    break
                if c == "$" and i + 1 < n and source[i + 1] == "{":
                    template_braces.append(0)
                    i += 2
                    break
                i += 1
            continue

        if template_braces:
            if ch == "{":
                template_braces[-1] += 1
                i += 1
                continue
            if ch == "}":
                if template_braces[-1] == 0:
                    template_braces.pop()
                    i += 1
                    # Resume scanning template literal body.
                    while i < n:
                        c = source[i]
                        if c == "\\":
                            if i + 1 < n and source[i + 1] == "\n":
                                line += 1
                            i += 2
                            continue
                        if c == "\n":
                            line += 1
                            i += 1
                            continue
                        if c == "`":
                            i += 1
                            break
                        if c == "$" and i + 1 < n and source[i + 1] == "{":
                            template_braces.append(0)
                            i += 2
                            break
                        i += 1
                    continue
                template_braces[-1] -= 1
                i += 1
                continue

        i += 1

    return blocks


def extract_experimental_tags(body: str) -> list[tuple[int, str]]:
    """Return `(line_offset, raw_block_content)` for each `@experimental` block tag.

    Matches TypeDoc's block-tag boundary: captures the remainder of the
    `@experimental` line plus any subsequent non-empty, non-`@tag` continuation
    lines in the same JSDoc comment so multi-line prose after `@experimental`
    is caught here too rather than only when TypeDoc runs.
    """
    lines = body.splitlines()
    found: list[tuple[int, str]] = []
    idx = 0
    while idx < len(lines):
        match = TAG_LINE_RE.match(lines[idx])
        if not match:
            idx += 1
            continue
        start_offset = idx
        parts = [match.group(1).strip()]
        idx += 1
        while idx < len(lines) and not ANY_TAG_LINE_RE.match(lines[idx]):
            text = JSDOC_LINE_PREFIX_RE.sub("", lines[idx]).strip()
            if text:
                parts.append(text)
            idx += 1
        content = "\n".join(part for part in parts if part)
        found.append((start_offset, content))
    return found


def check_source(path: Path, source: str, declared: set[str]) -> list[str]:
    """Validate every `@experimental` tag in one TypeScript source file."""
    errors: list[str] = []
    rel = path.as_posix()
    for start_line, body in iter_jsdoc_blocks(source):
        seen_in_block: set[str] = set()
        for offset, arg in extract_experimental_tags(body):
            lineno = start_line + offset
            if not arg:
                errors.append(
                    f"{rel}:{lineno}: @experimental tag requires a feature flag name from {DECLARATIONS}"
                )
                continue
            if not FLAG_KEY_RE.match(arg):
                errors.append(
                    f"{rel}:{lineno}: @experimental tag must name a single kebab-case feature flag key, got {arg!r}"
                )
                continue
            if arg not in declared:
                errors.append(
                    f"{rel}:{lineno}: @experimental flag {arg!r} is not declared in {DECLARATIONS}"
                )
                continue
            if arg in seen_in_block:
                errors.append(
                    f"{rel}:{lineno}: duplicate @experimental flag {arg!r} in the same JSDoc comment"
                )
                continue
            seen_in_block.add(arg)
    return errors


def check_tree(root: Path = Path(".")) -> list[str]:
    declarations_path = root / DECLARATIONS
    try:
        raw = json.loads(declarations_path.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            return [f"{DECLARATIONS}: expected a JSON object of flag declarations"]
        declared = set(raw.keys())
    except (OSError, json.JSONDecodeError) as error:
        return [f"{DECLARATIONS}: {error}"]

    sdk_dir = root / SDK_SRC
    if not sdk_dir.is_dir():
        return [f"{SDK_SRC}: directory not found"]

    errors: list[str] = []
    for file_path in sorted(sdk_dir.rglob("*.ts")):
        if not is_sdk_source(file_path):
            continue
        rel = file_path.relative_to(root)
        text = file_path.read_text(encoding="utf-8")
        errors.extend(check_source(rel, text, declared))
    return errors


def main() -> int:
    errors = check_tree()
    for error in errors:
        print(error)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
