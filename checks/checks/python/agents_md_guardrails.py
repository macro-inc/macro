"""Guardrails for AGENTS.md, CLAUDE.md, and .agents/rules/ across the repository.

Auto-loaded instruction and rule files consume context in every agent session,
degrade adherence when bloated, and go stale when PRs append prose narration.
This check enforces five invariants across the whole tree:

1. Symlink parity: repo-root `AGENTS.md` symlinks to `CLAUDE.md`; every
   subdirectory `AGENTS.md` (except `.agents/templates/AGENTS.md`) has a
   sibling `CLAUDE.md -> AGENTS.md` symlink; no orphan `CLAUDE.md` exists
   without a sibling `AGENTS.md` (outside explicit standalone runtime files).
2. Instruction file budgets: subdirectory `AGENTS.md` files stay within
   50 lines / 3,000 bytes; `apps/web/AGENTS.md` within 80 lines / 5,000 bytes;
   repo-root `CLAUDE.md` within 120 lines / 7,000 bytes.
3. Rule file budgets & frontmatter: every `.agents/rules/**/*.md` stays within
   60 lines / 4,000 bytes, has valid YAML frontmatter, and keeps `paths` and
   `globs` aligned when both are specified.
4. Blanket auto-load cap: the total size of all `.agents/rules/**/*.md` files
   whose frontmatter sets `alwaysApply: true` or matches a blanket repo-wide or
   web-wide glob (`*`, `**`, `apps/web/**`, `apps/web/src/**`, `**/*.tsx`, etc.)
   stays within 25,000 bytes.
5. Link integrity: relative markdown links inside `AGENTS.md`, `CLAUDE.md`, and
   `.agents/rules/**/*.md` resolve to existing paths in the repository.

Move deep runbooks/catalogs to `docs/` or `README.md`, enforce mechanical rules
in `rules/ast-grep/` or `checks/`, and only add a subdirectory `AGENTS.md` when
a directory has non-obvious invariants or gotchas.
"""

import os
import re
import sys
from pathlib import Path

DEFAULT_MAX_LINES = 50
DEFAULT_MAX_BYTES = 3_000

# Multi-domain roots with explicit budgets: path -> (max_lines, max_bytes).
BUDGETS: dict[str, tuple[int, int]] = {
    "CLAUDE.md": (120, 7_000),
    "apps/web/AGENTS.md": (80, 5_000),
}

# Per-file and aggregate blanket auto-load budgets for .agents/rules/**/*.md.
RULE_MAX_LINES = 60
RULE_MAX_BYTES = 4_000
BLANKET_RULES_MAX_BYTES = 25_000

# Globs broad enough to auto-load across all repo or web edits.
BLANKET_GLOBS: set[str] = {
    "*",
    "**",
    "**/*",
    "**/*.ts",
    "**/*.tsx",
    "**/*.js",
    "**/*.jsx",
    "**/*.css",
    "apps/web/**",
    "apps/web/**/*",
    "apps/web/**/*.ts",
    "apps/web/**/*.tsx",
    "apps/web/**/*.css",
    "apps/web/src/**",
    "apps/web/src/**/*",
    "apps/web/src/**/*.ts",
    "apps/web/src/**/*.tsx",
    "apps/web/src/**/*.css",
}

# Non-guidance templates or deployed runtime payloads exempted from repo doc budgets.
TEMPLATE_FILES: set[str] = {
    ".agents/templates/AGENTS.md",
    # Embedded into every hosted agent repo by crates/agent_git/build.rs; changing it
    # requires a teammate brain migration rather than a repo doc trim.
    "packages/starter-agent/AGENTS.md",
}
STANDALONE_CLAUDE_FILES: set[str] = {
    "nix/macro-box/files/etc/claude-code/CLAUDE.md",
}

# Existing offenders allowlisted for burn-down; keep empty and fail on stale entries.
ALLOWED: set[str] = set()

SKIP_DIRS: set[str] = {
    ".git",
    ".cache",
    ".next",
    ".sqlx",
    "__pycache__",
    "dist",
    "node_modules",
    "target",
    "vendor",
}

# Seeded fixture trees that simulate external agent repos rather than repo guidance.
SKIP_PATH_PREFIXES: tuple[str, ...] = (
    "packages/teammate/.migrations",
)

FENCED_BLOCK_RE = re.compile(r"```.*?```", re.DOTALL)
INLINE_CODE_RE = re.compile(r"`[^`\n]+`")
MD_LINK_RE = re.compile(r"!?\[[^\]]*\]\(([^)]+)\)")


def walk_instruction_files(root: Path) -> tuple[list[Path], list[Path]]:
    """Return sorted repo-relative paths for all AGENTS.md and CLAUDE.md files."""
    agents_files: list[Path] = []
    claude_files: list[Path] = []
    for dirpath, dirnames, filenames in os.walk(root):
        rel_dir = Path(dirpath).relative_to(root)
        dirnames[:] = sorted(
            d
            for d in dirnames
            if d not in SKIP_DIRS
            and (rel_dir / d).as_posix() not in SKIP_PATH_PREFIXES
        )
        for name in filenames:
            if name == "AGENTS.md":
                agents_files.append(rel_dir / name)
            elif name == "CLAUDE.md":
                claude_files.append(rel_dir / name)
    agents_files.sort()
    claude_files.sort()
    return agents_files, claude_files


def walk_rule_files(root: Path) -> list[Path]:
    """Return sorted repo-relative paths for all `.agents/rules/**/*.md` files."""
    rules_dir = root / ".agents" / "rules"
    if not rules_dir.is_dir():
        return []
    return sorted(p.relative_to(root) for p in rules_dir.rglob("*.md") if not p.is_symlink())


def _unquote(value: str) -> str:
    value = value.strip()
    if len(value) >= 2 and value[0] == value[-1] and value[0] in ("'", '"'):
        return value[1:-1].strip()
    return value


def _split_inline_patterns(raw: str) -> list[str]:
    raw = _unquote(raw)
    if not raw:
        return []
    if raw.startswith("[") and raw.endswith("]"):
        raw = raw[1:-1]
    return [_unquote(part) for part in raw.split(",") if _unquote(part)]


def parse_rule_frontmatter(text: str) -> tuple[bool, list[str], list[str], str | None]:
    """Parse minimal YAML frontmatter from a rule file using stdlib only.

    Returns `(always_apply, paths, globs, error)`.
    """
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return False, [], [], "missing YAML frontmatter opening `---`"

    end_idx: int | None = None
    for idx in range(1, len(lines)):
        if lines[idx].strip() == "---":
            end_idx = idx
            break
    if end_idx is None:
        return False, [], [], "unclosed YAML frontmatter (missing closing `---`)"

    always_apply = False
    paths: list[str] = []
    globs: list[str] = []
    active_list: str | None = None

    for raw_line in lines[1:end_idx]:
        stripped = raw_line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if active_list and raw_line.startswith((" ", "\t")) and stripped.startswith("- "):
            item = _unquote(stripped[2:])
            if item:
                if active_list == "paths":
                    paths.append(item)
                elif active_list == "globs":
                    globs.append(item)
            continue

        active_list = None
        if ":" not in raw_line:
            continue
        key, rest = raw_line.split(":", 1)
        key = key.strip()
        rest = rest.strip()
        if key == "alwaysApply":
            always_apply = _unquote(rest).lower() == "true"
        elif key == "paths":
            if rest:
                paths.extend(_split_inline_patterns(rest))
            else:
                active_list = "paths"
        elif key == "globs":
            if rest:
                globs.extend(_split_inline_patterns(rest))
            else:
                active_list = "globs"

    return always_apply, paths, globs, None


def is_blanket_glob(pattern: str) -> bool:
    """Return True if `pattern` auto-loads across the whole repo or all web files."""
    norm = pattern.strip().lstrip("./")
    if norm in BLANKET_GLOBS:
        return True
    # Catch variations like `apps/web/**.*` or `*.*`.
    if norm.startswith("*") and "/" not in norm:
        return True
    return False


def check_links(root: Path, rel_path: Path, text: str) -> list[str]:
    """Return error strings for any broken relative markdown link in `text`."""
    stripped = FENCED_BLOCK_RE.sub("", text)
    stripped = INLINE_CODE_RE.sub("", stripped)
    errors: list[str] = []
    for match in MD_LINK_RE.finditer(stripped):
        raw_target = match.group(1).strip()
        # Strip optional markdown link title: path "title"
        target = raw_target.split()[0] if raw_target else ""
        if not target or target.startswith(("http://", "https://", "mailto:", "#")):
            continue
        path_part = target.split("#", 1)[0]
        if not path_part or "<" in path_part or ">" in path_part:
            continue
        rel_candidate = (root / rel_path.parent / path_part).resolve()
        root_candidate = (root / path_part).resolve()
        if not rel_candidate.exists() and not root_candidate.exists():
            errors.append(f"{rel_path.as_posix()}: broken markdown link `{target}`")
    return errors


def check_rules(root: Path) -> list[str]:
    """Validate `.agents/rules/**/*.md` budgets, frontmatter, links, and blanket cap."""
    errors: list[str] = []
    blanket_entries: list[tuple[str, int, str]] = []

    for rel in walk_rule_files(root):
        rel_str = rel.as_posix()
        full = root / rel
        raw = full.read_bytes()
        text = raw.decode("utf-8", errors="replace")
        line_count = len(text.splitlines())
        byte_count = len(raw)

        if rel_str not in ALLOWED and (
            line_count > RULE_MAX_LINES or byte_count > RULE_MAX_BYTES
        ):
            errors.append(
                f"{rel_str}: {line_count} lines / {byte_count:,} bytes exceeds rule budget "
                f"({RULE_MAX_LINES} lines / {RULE_MAX_BYTES:,} bytes); move reference catalogs "
                "to docs/ or enforce in rules/ast-grep/ or checks/"
            )

        always_apply, paths, globs, fm_err = parse_rule_frontmatter(text)
        if fm_err:
            errors.append(f"{rel_str}: {fm_err}")
        else:
            if paths and globs and set(paths) != set(globs):
                errors.append(
                    f"{rel_str}: frontmatter `paths` and `globs` differ "
                    f"(paths={sorted(set(paths))}, globs={sorted(set(globs))})"
                )
            all_patterns = paths + globs
            if always_apply:
                blanket_entries.append((rel_str, byte_count, "alwaysApply: true"))
            else:
                matched = [p for p in all_patterns if is_blanket_glob(p)]
                if matched:
                    blanket_entries.append((rel_str, byte_count, matched[0]))

        errors.extend(check_links(root, rel, text))

    blanket_total = sum(b for _, b, _ in blanket_entries)
    if blanket_total > BLANKET_RULES_MAX_BYTES:
        breakdown = ", ".join(
            f"{path} ({b:,}B via `{reason}`)"
            for path, b, reason in sorted(blanket_entries, key=lambda item: -item[1])
        )
        errors.append(
            f".agents/rules/: blanket/alwaysApply rules total {blanket_total:,} bytes, "
            f"exceeding {BLANKET_RULES_MAX_BYTES:,} byte cap; narrow globs or trim prose "
            f"({breakdown})"
        )

    return errors


def check_tree(root: Path) -> list[str]:
    """Validate all AGENTS.md, CLAUDE.md, and .agents/rules/ files under `root`."""
    agents_files, claude_files = walk_instruction_files(root)
    errors: list[str] = []
    seen_real_files: set[str] = set()

    # 1. Root symlink parity (AGENTS.md -> CLAUDE.md) when root CLAUDE.md exists.
    root_claude = root / "CLAUDE.md"
    root_agents = root / "AGENTS.md"
    if root_claude.exists() and not root_claude.is_symlink():
        if not root_agents.is_symlink() or os.readlink(root_agents) != "CLAUDE.md":
            errors.append("AGENTS.md: root AGENTS.md must be a symlink to `CLAUDE.md`")

    # 2. Subdirectory symlink parity and orphan CLAUDE.md detection.
    for rel in agents_files:
        rel_str = rel.as_posix()
        full = root / rel
        if rel_str == "AGENTS.md":
            if not full.is_symlink():
                errors.append("AGENTS.md: root AGENTS.md must symlink to `CLAUDE.md`")
            continue
        if full.is_symlink():
            errors.append(f"{rel_str}: subdirectory AGENTS.md must be a real file, not a symlink")
            continue
        if rel_str in TEMPLATE_FILES:
            continue
        seen_real_files.add(rel_str)
        sibling_claude = full.parent / "CLAUDE.md"
        if not sibling_claude.is_symlink():
            errors.append(
                f"{(rel.parent / 'CLAUDE.md').as_posix()}: missing or non-symlink sibling; "
                "run `ln -s AGENTS.md CLAUDE.md`"
            )
        elif os.readlink(sibling_claude) != "AGENTS.md":
            errors.append(
                f"{(rel.parent / 'CLAUDE.md').as_posix()}: symlink points to "
                f"`{os.readlink(sibling_claude)}`, expected `AGENTS.md`"
            )

    for rel in claude_files:
        rel_str = rel.as_posix()
        full = root / rel
        if rel_str == "CLAUDE.md":
            if not full.is_symlink():
                seen_real_files.add(rel_str)
            continue
        if rel_str in STANDALONE_CLAUDE_FILES:
            continue
        sibling_agents = full.parent / "AGENTS.md"
        if not sibling_agents.exists():
            errors.append(
                f"{rel_str}: orphan CLAUDE.md without sibling AGENTS.md "
                "(rename to AGENTS.md and symlink CLAUDE.md -> AGENTS.md)"
            )

    # 3. Budget and link checks on every real instruction file.
    for rel_str in sorted(seen_real_files):
        rel = Path(rel_str)
        full = root / rel
        raw = full.read_bytes()
        text = raw.decode("utf-8", errors="replace")
        line_count = len(text.splitlines())
        byte_count = len(raw)
        max_lines, max_bytes = BUDGETS.get(rel_str, (DEFAULT_MAX_LINES, DEFAULT_MAX_BYTES))
        if rel_str not in ALLOWED and (line_count > max_lines or byte_count > max_bytes):
            errors.append(
                f"{rel_str}: {line_count} lines / {byte_count:,} bytes exceeds budget "
                f"({max_lines} lines / {max_bytes:,} bytes); move runbooks to docs/ or "
                "enforce in code/ast-grep/checks (see .agents/templates/AGENTS.md)"
            )
        errors.extend(check_links(root, rel, text))

    # 4. Path-scoped rules under .agents/rules/**/*.md.
    errors.extend(check_rules(root))

    # 5. Fail on stale allowlist entries so ALLOWED only shrinks.
    for entry in sorted(ALLOWED):
        full = root / entry
        if not full.exists():
            errors.append(
                f"checks/checks/python/agents_md_guardrails.py: `{entry}` no longer exists; "
                "remove it from ALLOWED"
            )
            continue
        raw = full.read_bytes()
        line_count = len(raw.decode("utf-8", errors="replace").splitlines())
        if entry.startswith(".agents/rules/"):
            max_lines, max_bytes = RULE_MAX_LINES, RULE_MAX_BYTES
        else:
            max_lines, max_bytes = BUDGETS.get(entry, (DEFAULT_MAX_LINES, DEFAULT_MAX_BYTES))
        if line_count <= max_lines and len(raw) <= max_bytes:
            errors.append(
                f"checks/checks/python/agents_md_guardrails.py: `{entry}` now fits within budget; "
                "remove it from ALLOWED"
            )

    return errors


def main() -> int:
    errors = check_tree(Path("."))
    for err in errors:
        print(err)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
