import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import local_image_workspaces as rule  # noqa: E402


class LocalImageWorkspaces(unittest.TestCase):
    def run_check(self, includes: str) -> tuple[int, str]:
        with tempfile.TemporaryDirectory() as root, contextlib.chdir(root):
            members = ["packages/lib", "services/app", "services/bots/new"]
            Path("package.json").write_text(json.dumps({"workspaces": {"packages": members}}))
            rule.IGNORE.parent.mkdir()
            rule.IGNORE.write_text("*\n!packages\n!services/app\n" + includes)
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                code = rule.main()
            return code, output.getvalue()

    def test_missing_nested_member_names_the_exact_include(self) -> None:
        code, output = self.run_check("!services/bots/newer/package.json\n")
        self.assertEqual(code, 1)
        self.assertIn("add !services/bots/new/package.json ", output)
        self.assertEqual(len(output.splitlines()), 1)

    def test_included_directory_or_manifest_passes(self) -> None:
        self.assertEqual(self.run_check("!services/bots/new/package.json\n"), (0, ""))


if __name__ == "__main__":
    unittest.main()
