"""Every pattern skill parses and is listed, by name, in both pattern lists.

Agents find a pattern skill by its frontmatter `name` and `description`, by
the root `CLAUDE.md` line that names every pattern skill, and by the Index of
the `pattern-pattern` skill. A description whose ` #` or `: ` breaks the YAML
is cut short or dropped, and a list that misses a skill (or names one that is
gone) sends the next change to the wrong place.

For every `.agents/skills/pattern-*/SKILL.md`: the frontmatter is the subset of
YAML skills use, read by a strict parser here (`key: value` lines whose value is
a plain scalar with no `: ` or ` #`, a double-quoted string read as JSON, a
single-quoted string, or a `>`/`|` block scalar of indented lines); `name`
equals the directory name; and `description` is not empty. The Index table of
`.agents/skills/pattern-pattern/SKILL.md` and the `- **Pattern skills**` bullet
of the root `CLAUDE.md` (its comma-separated topics after the `:`) each name
exactly the `pattern-*` directories, plus the skills in `PENDING`, which land in
their own pull request.
"""

import json
import re
import sys
from pathlib import Path

SKILLS = Path(".agents/skills")
INDEX = SKILLS / "pattern-pattern" / "SKILL.md"
ROOT_GUIDE = Path("CLAUDE.md")
ROOT_BULLET = "- **Pattern skills**"
# Skills listed ahead of the pull request that adds their directory. That pull
# request deletes its line here.
PENDING = {
    "pattern-cli",  # remove in #14507
    "pattern-rpc",  # remove in #12888
}
LINE = re.compile(r"^(?P<key>[a-z][a-z0-9_-]*):(?: (?P<value>.*))?$")
BLOCK = re.compile(r"^[>|][+-]?$")
# A plain scalar may not start with a YAML indicator.
INDICATOR = re.compile(r"^[-?:,\[\]{}#&*!|>'\"%@`]")
INDEX_ROW = re.compile(r"^\|\s*(?:\[(?P<link>pattern-[a-z0-9-]+)\]\([^)]*\)|`(?P<code>pattern-[a-z0-9-]+)`)\s*\|")


class FrontmatterError(Exception):
    pass


def scalar(text: str) -> str:
    if text.startswith('"'):
        try:
            value = json.loads(text)
        except json.JSONDecodeError as error:
            raise FrontmatterError(f"bad double-quoted string: {error.msg}") from None
        if not isinstance(value, str):
            raise FrontmatterError("bad double-quoted string")
        return value
    if text.startswith("'"):
        if len(text) < 2 or not text.endswith("'") or "'" in text[1:-1].replace("''", ""):
            raise FrontmatterError("bad single-quoted string")
        return text[1:-1].replace("''", "'")
    if INDICATOR.match(text):
        raise FrontmatterError(f"plain value starts with {text[0]!r}; quote it")
    if ": " in text or text.endswith(":"):
        raise FrontmatterError("plain value contains `: `; quote it")
    if " #" in text:
        raise FrontmatterError("plain value contains ` #`, which starts a comment; quote it")
    return text.strip()


def parse_frontmatter(text: str) -> dict[str, str]:
    lines = text.split("\n")
    if lines[0] != "---":
        raise FrontmatterError("no frontmatter: the file starts with a `---` line")
    try:
        end = lines.index("---", 1)
    except ValueError:
        raise FrontmatterError("frontmatter has no closing `---` line") from None
    fields: dict[str, str] = {}
    body = lines[1:end]
    index = 0
    while index < len(body):
        line = body[index]
        number = index + 2
        index += 1
        match = LINE.match(line)
        if not match:
            raise FrontmatterError(f"line {number}: expected `key: value`, got {line!r}")
        key, value = match["key"], match["value"]
        if key in fields:
            raise FrontmatterError(f"line {number}: duplicate key `{key}`")
        if value is None or value == "" or BLOCK.match(value):
            # A block scalar or a nested map: its lines are indented.
            block = []
            while index < len(body) and (body[index].startswith(" ") or body[index] == ""):
                block.append(body[index].strip())
                index += 1
            if not block:
                raise FrontmatterError(f"line {number}: `{key}` has no value")
            fields[key] = " ".join(part for part in block if part)
            continue
        fields[key] = scalar(value)
    return fields


def indexed() -> set[str]:
    names = set()
    in_index = False
    for line in INDEX.read_text(encoding="utf-8").split("\n"):
        if line.startswith("## "):
            in_index = line.strip() == "## Index"
            continue
        if in_index:
            row = INDEX_ROW.match(line)
            if row:
                names.add(row["link"] or row["code"])
    return names


def root_listed() -> set[str]:
    """The topics after the bullet's `:`, each read as `pattern-<topic>`."""
    lines: list[str] = []
    for line in ROOT_GUIDE.read_text(encoding="utf-8").split("\n"):
        if line.startswith(ROOT_BULLET):
            lines.append(line)
        elif lines and line.startswith("  "):
            lines.append(line)
        elif lines:
            break
    if not lines:
        return set()
    text = " ".join(part.strip() for part in lines).split(": ", 1)[-1].rstrip(".")
    return {f"pattern-{topic.strip()}" for topic in text.split(",") if topic.strip()}


def list_problems(label: str, listed: set[str], expected: set[str]) -> list[str]:
    found = []
    for name in sorted(expected - listed):
        found.append(f"{label}: missing {name}")
    for name in sorted(listed - expected):
        found.append(f"{label}: lists {name}, which has no .agents/skills/{name}/ and is not pending")
    return found


def problems(path: Path) -> list[str]:
    directory = path.parent.name
    try:
        fields = parse_frontmatter(path.read_text(encoding="utf-8"))
    except FrontmatterError as error:
        return [str(error)]
    found = []
    if fields.get("name") != directory:
        found.append(f"`name: {fields.get('name')}` does not match its directory {directory}")
    if not fields.get("description"):
        found.append("`description` is missing or empty")
    return found


def main() -> int:
    for required in (INDEX, ROOT_GUIDE):
        if not required.exists():
            print(f"{required}: missing; it lists the pattern skills")
            return 1
    failed = False
    paths = sorted(SKILLS.glob("pattern-*/SKILL.md"))
    for path in paths:
        for problem in problems(path):
            print(f"{path}: {problem}")
            failed = True
    expected = {path.parent.name for path in paths} | PENDING
    lists = (
        (f"{INDEX} Index", indexed()),
        (f"{ROOT_GUIDE} `{ROOT_BULLET}` bullet", root_listed()),
    )
    for label, listed in lists:
        for problem in list_problems(label, listed, expected):
            print(problem)
            failed = True
    if failed:
        print(f"pattern skills: see the rules in {INDEX}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
