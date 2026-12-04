"""Guardrails for AGENTS.md and CLAUDE.md files across the repository.

Auto-loaded instruction files consume context in every agent session, degrade
adherence when bloated, and go stale when PRs append prose narration. This
check enforces three invariants across the whole tree:

1. Symlink parity: repo-root `AGENTS.md` symlinks to `CLAUDE.md`; every
   subdirectory `AGENTS.md` (except `.agents/templates/AGENTS.md`) has a
   sibling `CLAUDE.md -> AGENTS.md` symlink; no stray `CLAUDE.md` exists
   without a sibling `AGENTS.md` (outside explicit standalone runtime files).
2. Size budget: subdirectory `AGENTS.md` files stay within 90 lines and
   5,500 bytes (catching both vertical bloat and single-line wall-of-text
   packing); repo-root `CLAUDE.md` stays within 200 lines / 12,500 bytes;
   `apps/web/AGENTS.md` stays within 160 lines / 10,000 bytes.
3. Link integrity: relative markdown links inside `AGENTS.md` / `CLAUDE.md`
   resolve to existing paths in the repository.

Move deep runbooks/specs to `docs/` or `README.md`, enforce mechanical rules
in `rules/ast-grep/` or `checks/`, and keep `AGENTS.md` to entry points,
local check commands, and non-obvious gotchas (see `.agents/templates/AGENTS.md`).
"""

import os
import re
import sys
from pathlib import Path

DEFAULT_MAX_LINES = 90
DEFAULT_MAX_BYTES = 5_500

# Multi-domain roots with explicit budgets: path -> (max_lines, max_bytes).
BUDGETS: dict[str, tuple[int, int]] = {
    "CLAUDE.md": (200, 12_500),
    "apps/web/AGENTS.md": (160, 10_000),
}

# Non-guidance templates or deployed guest payloads exempted from sibling checks.
TEMPLATE_FILES: set[str] = {
    ".agents/templates/AGENTS.md",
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


def check_tree(root: Path) -> list[str]:
    """Validate all AGENTS.md / CLAUDE.md files under `root` and return findings."""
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

    # 4. Fail on stale allowlist entries so ALLOWED only shrinks.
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
