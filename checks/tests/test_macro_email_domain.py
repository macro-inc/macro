"""Exercise the email domain check against a temporary Git working tree."""

import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import macro_email_domain  # noqa: E402


class MacroEmailDomain(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        subprocess.run(["git", "init", "--quiet"], cwd=self.root, check=True)

    def write_tracked(self, path: str, content: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(content, encoding="utf-8")
        subprocess.run(["git", "add", "--", path], cwd=self.root, check=True)

    def run_check(self, baseline: dict[str, int]) -> tuple[int, str]:
        output = io.StringIO()
        with (
            contextlib.chdir(self.root),
            contextlib.redirect_stdout(output),
            mock.patch.object(macro_email_domain, "BASELINE", baseline),
        ):
            code = macro_email_domain.main()
        return code, output.getvalue()

    def test_clean_tree_ignores_untracked_files_and_prose(self) -> None:
        self.write_tracked("src/lib.rs", 'const DOMAIN: &str = "@example.com";\n')
        self.write_tracked("docs/guide.md", "Historical domain: @macro.com\n")
        self.write_tracked("apps/docs/teams.mdx", "Historical domain: @macro.com\n")
        self.write_tracked("postmortems/incident.md", "Historical domain: @macro.com\n")
        self.write_tracked("src/README.md", "Historical domain: @macro.com\n")
        (self.root / "untracked.py").write_text('DOMAIN = "@macro.com"\n', encoding="utf-8")
        self.assertEqual(self.run_check({}), (0, ""))

    def test_grandfathered_file_passes_at_its_limit(self) -> None:
        self.write_tracked("src/legacy.ts", 'const domains = ["@macro.com", "@MACRO.COM"];\n')
        self.assertEqual(self.run_check({"src/legacy.ts": 2}), (0, ""))

    def test_new_tracked_config_is_rejected_case_insensitively(self) -> None:
        self.write_tracked("infra/settings.json", '{\n  "domain": "@MACRO.COM"\n}\n')
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn("infra/settings.json: @macro.com count is 1 (+1 vs baseline of 0)", output)
        self.assertIn("use real feature flags to do this", output)

    def test_runtime_markdown_is_rejected(self) -> None:
        path = "crates/ai/routines/routine_program/src/code_steps.md"
        self.write_tracked(path, "Use @macro.com to select accounts.\n")
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn(f"{path}: @macro.com count is 1 (+1 vs baseline of 0)", output)
        self.assertIn("use real feature flags to do this", output)

    def test_only_historical_patches_are_excluded(self) -> None:
        self.write_tracked("tooling/scripts/crate_moves/hex_splits/history.patch", "+@macro.com\n")
        self.write_tracked("nix/active.patch", "+@macro.com\n")
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn("nix/active.patch: @macro.com count is 1", output)
        self.assertNotIn("history.patch", output)

    def test_repeated_occurrences_in_unstaged_edit_exceed_budget(self) -> None:
        path = "src/feature.ts"
        self.write_tracked(path, 'const domains = ["@macro.com"];\n')
        (self.root / path).write_text(
            'const domains = ["@macro.com", "@MACRO.COM"];\n', encoding="utf-8"
        )
        code, output = self.run_check({path: 1})
        self.assertEqual(code, 1)
        self.assertIn(f"{path}: @macro.com count is 2 (+1 vs baseline of 1)", output)
        self.assertIn("use real feature flags to do this", output)

    def test_lowering_the_count_requires_tightening_the_baseline(self) -> None:
        self.write_tracked("src/legacy.py", 'DOMAIN = "@macro.com"\n')
        code, output = self.run_check({"src/legacy.py": 2})
        self.assertEqual(code, 1)
        self.assertIn("src/legacy.py: stale @macro.com baseline of 2; lower it to 1", output)
        self.assertEqual(self.run_check({"src/legacy.py": 1}), (0, ""))

    def test_deleting_a_file_requires_removing_its_baseline(self) -> None:
        self.write_tracked("src/removed.ts", 'const domain = "@macro.com";\n')
        (self.root / "src/removed.ts").unlink()
        code, output = self.run_check({"src/removed.ts": 1})
        self.assertEqual(code, 1)
        self.assertIn("src/removed.ts: stale @macro.com baseline of 1; remove it", output)
        self.assertEqual(self.run_check({}), (0, ""))


if __name__ == "__main__":
    unittest.main()
