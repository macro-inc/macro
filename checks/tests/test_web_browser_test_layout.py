"""Exercise the browser test layout check against tracked paths in a temporary repo."""

import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import web_browser_test_layout  # noqa: E402


class WebBrowserTestLayout(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(contextlib.chdir(self.root))
        subprocess.run(["git", "init", "-q"], check=True)
        web_browser_test_layout.AST_GREP_RULE.parent.mkdir(parents=True)
        self.enterContext(patch.object(web_browser_test_layout, "LEGACY_FOLDERS"))
        self.allow()

    def allow(self, *folders: str) -> None:
        web_browser_test_layout.LEGACY_FOLDERS = folders
        rules = web_browser_test_layout.ast_grep_rules(folders)
        web_browser_test_layout.AST_GREP_RULE.write_text(rules)

    def track(self, path: str) -> None:
        file = Path(path)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.touch()
        subprocess.run(["git", "add", "--", path], check=True)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = web_browser_test_layout.main()
        return status, out.getvalue()

    def test_supported_locations_and_untracked_build_output_pass(self) -> None:
        self.track("apps/web/src/features/x/component.test.tsx")
        self.track("apps/web/tests/ui/browser-test/index.html")
        self.track("apps/web/tests/ui/component.browser.e2e.ts")
        generated = Path("apps/web/src/lib/graphql-cache/wasm-browser-test/cache_wasm.js")
        generated.parent.mkdir(parents=True)
        generated.touch()
        self.assertEqual(self.run_check(), (0, ""))

    def test_any_tracked_file_in_a_new_harness_fails(self) -> None:
        paths = (
            "apps/web/src/features/x/browser-test/index.html",
            "apps/web/src/features/x/mobile-browser-test/fixtures/data.json",
        )
        for path in paths:
            self.track(path)
        status, output = self.run_check()
        self.assertEqual(status, 1)
        for path in paths:
            self.assertIn(f"{path}:", output)

    def test_source_e2e_specs_fail_outside_harnesses_too(self) -> None:
        paths = ("apps/web/src/view.browser.e2e.tsx", "apps/web/src/view.app.e2e.ts")
        for path in paths:
            self.track(path)
        status, output = self.run_check()
        self.assertEqual(status, 1)
        for path in paths:
            self.assertIn(f"{path}:", output)

    def test_legacy_harness_and_separate_spec_folder_pass(self) -> None:
        harness = "apps/web/src/features/x/browser-test"
        specs = "apps/web/src/lib/fuzz"
        self.allow(harness, specs)
        self.track(f"{harness}/nested/index.html")
        self.track(f"{specs}/focus.browser.e2e.ts")
        self.assertEqual(self.run_check(), (0, ""))

    def test_nested_harness_requires_its_own_allowance(self) -> None:
        harness = "apps/web/src/features/x/browser-test"
        self.allow(harness)
        path = f"{harness}/new-browser-test/index.html"
        self.track(path)
        status, output = self.run_check()
        self.assertEqual(status, 1)
        self.assertIn(f"{path}:", output)

    def test_exceptions_fail_after_the_last_violation_is_removed(self) -> None:
        harness = "apps/web/src/features/x/browser-test"
        specs = "apps/web/src/lib/fuzz"
        self.allow(harness, specs)
        self.track(f"{harness}/index.html")
        self.track(f"{specs}/focus.browser.e2e.ts")
        self.track(f"{specs}/README.md")
        subprocess.run(
            ["git", "rm", "-f", "--", f"{harness}/index.html", f"{specs}/focus.browser.e2e.ts"],
            check=True,
            capture_output=True,
        )
        status, output = self.run_check()
        self.assertEqual(status, 1)
        for folder in (harness, specs):
            self.assertIn(f"{folder}: stale legacy browser test exception", output)

    def test_stale_generated_rules_fail(self) -> None:
        web_browser_test_layout.AST_GREP_RULE.write_text("")
        status, output = self.run_check()
        self.assertEqual(status, 1)
        self.assertIn("--sync-ast-grep", output)


if __name__ == "__main__":
    unittest.main()
