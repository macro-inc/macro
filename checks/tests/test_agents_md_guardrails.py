"""agents_md_guardrails fails on each mistake it guards against, in a throwaway tree."""

import contextlib
import io
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import agents_md_guardrails  # noqa: E402


class AgentsMdGuardrails(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "CLAUDE.md").write_text("# Root guide\n\nSee [docs](docs/guide.md).\n")
        os.symlink("CLAUDE.md", self.root / "AGENTS.md")
        (self.root / "docs").mkdir()
        (self.root / "docs/guide.md").write_text("# Guide\n")
        (self.root / "crates/good").mkdir(parents=True)
        (self.root / "crates/good/AGENTS.md").write_text("# good\n\n## Checks\n\n- `cargo test -p good`\n")
        os.symlink("AGENTS.md", self.root / "crates/good/CLAUDE.md")

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = agents_md_guardrails.main()
        return code, out.getvalue()

    def test_valid_tree_passes(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_missing_sibling_claude_symlink_fails(self) -> None:
        (self.root / "crates/bad").mkdir(parents=True)
        (self.root / "crates/bad/AGENTS.md").write_text("# bad\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/bad/CLAUDE.md: missing or non-symlink", out)

    def test_non_symlink_claude_file_fails(self) -> None:
        (self.root / "crates/copy").mkdir(parents=True)
        (self.root / "crates/copy/AGENTS.md").write_text("# copy\n")
        (self.root / "crates/copy/CLAUDE.md").write_text("@AGENTS.md\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/copy/CLAUDE.md: missing or non-symlink", out)

    def test_orphan_claude_file_fails(self) -> None:
        (self.root / "crates/orphan").mkdir(parents=True)
        (self.root / "crates/orphan/CLAUDE.md").write_text("# orphan\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/orphan/CLAUDE.md: orphan CLAUDE.md", out)

    def test_exceeding_line_budget_fails(self) -> None:
        (self.root / "crates/good/AGENTS.md").write_text(
            "# good\n" + "".join(f"- line {i}\n" for i in range(95))
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/good/AGENTS.md: 96 lines", out)
        self.assertIn("exceeds budget", out)

    def test_exceeding_byte_budget_on_few_lines_fails(self) -> None:
        (self.root / "crates/good/AGENTS.md").write_text("# good\n\n" + ("x" * 6000) + "\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/good/AGENTS.md: 3 lines / 6,009 bytes exceeds budget", out)

    def test_broken_relative_markdown_link_fails(self) -> None:
        (self.root / "crates/good/AGENTS.md").write_text(
            "# good\n\nSee [missing](../../docs/does-not-exist.md).\n"
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("broken markdown link `../../docs/does-not-exist.md`", out)

    def test_links_in_code_blocks_are_ignored(self) -> None:
        (self.root / "crates/good/AGENTS.md").write_text(
            "# good\n\n```md\n[example](not/real.md)\n```\n`[inline](not/real.md)`\n"
        )
        self.assertEqual(self.run_check(), (0, ""))

    def test_stale_allowlist_entry_fails(self) -> None:
        with mock.patch.object(agents_md_guardrails, "ALLOWED", {"crates/good/AGENTS.md"}):
            code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("now fits within budget; remove it from ALLOWED", out)

    def test_teammate_migration_fixtures_are_ignored(self) -> None:
        fixture = self.root / "packages/teammate/.migrations/03/test/seeded/after"
        fixture.mkdir(parents=True)
        (fixture / "AGENTS.md").write_text("# seeded fixture\n")
        (fixture / "CLAUDE.md").write_text("# seeded fixture copy\n")
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
