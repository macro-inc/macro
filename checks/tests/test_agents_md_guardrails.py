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

    def write_rule(self, rel: str, content: str) -> None:
        path = self.root / ".agents/rules" / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)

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

    def test_exceeding_subdir_line_budget_fails(self) -> None:
        (self.root / "crates/good/AGENTS.md").write_text(
            "# good\n" + "".join(f"- line {i}\n" for i in range(52))
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/good/AGENTS.md: 53 lines", out)
        self.assertIn("50 lines / 3,000 bytes", out)

    def test_exceeding_subdir_byte_budget_on_few_lines_fails(self) -> None:
        (self.root / "crates/good/AGENTS.md").write_text("# good\n\n" + ("x" * 3100) + "\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/good/AGENTS.md: 3 lines / 3,109 bytes exceeds budget", out)

    def test_root_and_web_root_budgets_enforced(self) -> None:
        (self.root / "CLAUDE.md").write_text("# Root\n" + "".join(f"- {i}\n" for i in range(125)))
        (self.root / "apps/web").mkdir(parents=True)
        (self.root / "apps/web/AGENTS.md").write_text(
            "# Web\n" + "".join(f"- {i}\n" for i in range(85))
        )
        os.symlink("AGENTS.md", self.root / "apps/web/CLAUDE.md")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("CLAUDE.md: 126 lines", out)
        self.assertIn("120 lines / 7,000 bytes", out)
        self.assertIn("apps/web/AGENTS.md: 86 lines", out)
        self.assertIn("80 lines / 5,000 bytes", out)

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

    def test_starter_agent_product_template_is_exempt(self) -> None:
        starter = self.root / "packages/starter-agent"
        starter.mkdir(parents=True)
        (starter / "AGENTS.md").write_text(
            "# starter-agent\n" + "".join(f"- line {i}\n" for i in range(65))
        )
        os.symlink("AGENTS.md", starter / "CLAUDE.md")
        self.assertEqual(self.run_check(), (0, ""))

    def test_rule_per_file_line_and_byte_budget_enforced(self) -> None:
        self.write_rule(
            "web/too-long.md",
            '---\ndescription: "Test"\npaths:\n  - "apps/web/src/components/**"\n'
            'globs: "apps/web/src/components/**"\nalwaysApply: false\n---\n'
            + "".join(f"- rule {i}\n" for i in range(60)),
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn(".agents/rules/web/too-long.md:", out)
        self.assertIn("60 lines / 4,000 bytes", out)

    def test_rule_paths_and_globs_mismatch_fails(self) -> None:
        self.write_rule(
            "web/mismatch.md",
            '---\ndescription: "Test"\npaths:\n  - "apps/web/src/components/**"\n'
            'globs: "apps/web/**"\nalwaysApply: false\n---\n# Rule\n',
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("frontmatter `paths` and `globs` differ", out)

    def test_rule_broken_link_fails(self) -> None:
        self.write_rule(
            "web/link.md",
            '---\ndescription: "Test"\npaths:\n  - "apps/web/src/components/**"\n'
            'globs: "apps/web/src/components/**"\nalwaysApply: false\n---\n'
            "See [missing](../../../docs/nope.md).\n",
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn(".agents/rules/web/link.md: broken markdown link", out)

    def test_blanket_rules_total_byte_cap_enforced_and_narrow_excluded(self) -> None:
        # 7 blanket/alwaysApply rules * ~3,800B = ~26,600B > 25,000B cap.
        pad = "a" * 3700
        self.write_rule(
            "global.md",
            f'---\ndescription: "G"\nalwaysApply: true\n---\n{pad}\n',
        )
        for idx in range(6):
            self.write_rule(
                f"web/blanket-{idx}.md",
                f'---\ndescription: "B{idx}"\npaths:\n  - "apps/web/**"\n'
                f'globs: "apps/web/**"\nalwaysApply: false\n---\n{pad}\n',
            )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("blanket/alwaysApply rules total", out)
        self.assertIn("exceeding 25,000 byte cap", out)

        # Narrowing 2 of them off blanket globs brings blanket total below 25,000B.
        for idx in (4, 5):
            self.write_rule(
                f"web/blanket-{idx}.md",
                f'---\ndescription: "N{idx}"\npaths:\n  - "apps/web/src/components/**"\n'
                f'globs: "apps/web/src/components/**"\nalwaysApply: false\n---\n{pad}\n',
            )
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
