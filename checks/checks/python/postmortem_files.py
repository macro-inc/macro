"""Every file under postmortems/ is named and fronted as postmortems/TEMPLATE.md says.

Agents find earlier fixes by searching postmortem names and frontmatter
(postmortems/README.md), so a misnamed file, a date that is not a date, or a
frontmatter key with a typo hides that fix from the next search.

A postmortem is `postmortems/<YYYY>/<YYYY-MM-DD>-pr<N>-<slug>.md`: the folder is
the date's year, the date is real, and the slug is lowercase `[a-z0-9-]+`. Its
frontmatter is the template's subset of YAML, read by a strict parser here:
`key: value` lines, a double-quoted string as JSON, and lists as `key: []` or
`key:` followed by `  - "item"` lines. The required keys are present, `pr` and
`date` match the file name, `severity` and `source` take the README's values,
and no template placeholder is left. Listed `paths` need not still exist.
"""

import datetime
import json
import re
import sys
from pathlib import Path

ROOT = Path("postmortems")
EXEMPT = {ROOT / "README.md", ROOT / "TEMPLATE.md"}
NAME = re.compile(r"^(?P<date>\d{4}-\d{2}-\d{2})-pr(?P<pr>[1-9]\d*)-(?P<slug>[a-z0-9-]+)\.md$")
REQUIRED = ("pr", "title", "date", "area", "crates", "paths", "severity", "source")
# Backfill writes `paths_total` when a PR changed more files than `paths` lists.
OPTIONAL = ("paths_total",)
LISTS = {"crates", "paths"}
INTEGERS = {"pr", "paths_total"}
SEVERITIES = {"user-facing", "internal", "ci"}
SOURCES = {"written", "backfilled", "enriched"}
# Template text that only appears unfilled; a body may still mention `YYYY-MM-DD`.
PLACEHOLDERS = ("fix(scope): summary", "merged YYYY-MM-DD", "/pull/0)")
LINE = re.compile(r"^(?P<key>[a-z_]+):(?: (?P<value>.*))?$")
ITEM = re.compile(r"^  - (?P<value>.+)$")
PLAIN = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")


class FrontmatterError(Exception):
    pass


def scalar(text: str) -> str | int:
    """A double-quoted JSON string, a plain integer, or a plain word."""
    if text.startswith('"'):
        try:
            value = json.loads(text)
        except json.JSONDecodeError as error:
            raise FrontmatterError(f"bad quoted string {text}: {error.msg}") from None
        if not isinstance(value, str):
            raise FrontmatterError(f"bad quoted string {text}")
        return value
    if re.fullmatch(r"0|[1-9]\d*", text):
        return int(text)
    if PLAIN.match(text):
        return text
    raise FrontmatterError(f"value {text!r} must be a plain word or a double-quoted string")


def parse_frontmatter(text: str) -> dict[str, str | int | list[str | int]]:
    lines = text.split("\n")
    if lines[0] != "---":
        raise FrontmatterError("no frontmatter: the file starts with a `---` line")
    try:
        end = lines.index("---", 1)
    except ValueError:
        raise FrontmatterError("frontmatter has no closing `---` line") from None
    fields: dict[str, str | int | list[str | int]] = {}
    current_list: list[str | int] | None = None
    for number, line in enumerate(lines[1:end], start=2):
        item = ITEM.match(line)
        if item:
            if current_list is None:
                raise FrontmatterError(f"line {number}: list item outside a list")
            current_list.append(scalar(item["value"]))
            continue
        match = LINE.match(line)
        if not match:
            raise FrontmatterError(f"line {number}: expected `key: value`, got {line!r}")
        key, value = match["key"], match["value"]
        if key in fields:
            raise FrontmatterError(f"line {number}: duplicate key `{key}`")
        if key not in REQUIRED and key not in OPTIONAL:
            raise FrontmatterError(f"line {number}: unknown key `{key}`")
        current_list = None
        if key in LISTS:
            if value == "[]":
                fields[key] = []
            elif value is None:
                current_list = fields[key] = []
            else:
                raise FrontmatterError(f"line {number}: `{key}` is a list: `{key}: []` or `  - ` items")
        elif value is None or value == "":
            raise FrontmatterError(f"line {number}: `{key}` has no value")
        else:
            fields[key] = scalar(value)
    return fields


def problems(path: Path) -> list[str]:
    relative = path.relative_to(ROOT)
    name = NAME.match(path.name)
    if len(relative.parts) != 2 or not name:
        return ["name it postmortems/<YYYY>/<YYYY-MM-DD>-pr<N>-<slug>.md, slug lowercase [a-z0-9-]+"]
    found = []
    try:
        date = datetime.date.fromisoformat(name["date"])
    except ValueError:
        return [f"{name['date']} is not a real date"]
    if relative.parts[0] != str(date.year):
        found.append(f"in folder {relative.parts[0]}/, but dated {date.year}")
    text = path.read_text(encoding="utf-8")
    try:
        fields = parse_frontmatter(text)
    except FrontmatterError as error:
        return found + [str(error)]
    missing = [key for key in REQUIRED if key not in fields]
    if missing:
        found.append(f"frontmatter lacks {', '.join(missing)}")
    for key in INTEGERS & fields.keys():
        if not isinstance(fields[key], int):
            found.append(f"`{key}` is not a number")
    for key in LISTS & fields.keys():
        if not all(isinstance(item, str) for item in fields[key]):
            found.append(f"`{key}` items must be double-quoted strings")
    for key in ("title", "date", "area", "severity", "source"):
        if key in fields and not isinstance(fields[key], str):
            found.append(f"`{key}` is not a string")
    if fields.get("pr") == 0:
        found.append("`pr: 0` is the template placeholder")
    elif "pr" in fields and fields["pr"] != int(name["pr"]):
        found.append(f"`pr: {fields['pr']}` does not match pr{name['pr']} in the name")
    if fields.get("date") == "YYYY-MM-DD":
        found.append("`date: YYYY-MM-DD` is the template placeholder")
    elif "date" in fields and fields["date"] != name["date"]:
        found.append(f"`date: {fields['date']}` does not match {name['date']} in the name")
    if "severity" in fields and fields["severity"] not in SEVERITIES:
        found.append(f"`severity: {fields['severity']}` is not one of {', '.join(sorted(SEVERITIES))}")
    if "source" in fields and fields["source"] not in SOURCES:
        found.append(f"`source: {fields['source']}` is not one of {', '.join(sorted(SOURCES))}")
    for placeholder in PLACEHOLDERS:
        if placeholder in text:
            found.append(f"template placeholder `{placeholder}` left in")
    return found


def main() -> int:
    failed = False
    for path in sorted(ROOT.rglob("*")):
        if path.is_dir() or path in EXEMPT:
            continue
        for problem in problems(path):
            print(f"{path}: {problem}")
            failed = True
    if failed:
        print("postmortems/: see postmortems/README.md and TEMPLATE.md for the format")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
