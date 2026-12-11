"""posthog_feature_flags fails when a declared key is missing in PostHog.

The two network reads (the key, PostHog's definitions) are replaced by fakes.
"""

import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest
import urllib.error
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import posthog_feature_flags  # noqa: E402

DECLARED = {
    "enable-foo": {"description": "Foo.", "local": True},
    "enable-bar": {"description": "Bar.", "local": False},
}


def flag(key: str, **fields: object) -> dict:
    return {"key": key, "active": True, "deleted": False, **fields}


class PostHogFeatureFlags(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "feature-flags.json").write_text(json.dumps(DECLARED))

    def run_check(
        self,
        definitions: list[dict] | Exception,
        env: dict[str, str] | None = None,
        key: str | None | Exception = "phs_test",
    ) -> tuple[int, str]:
        def read_key(_env: dict[str, str]) -> str | None:
            if isinstance(key, Exception):
                raise key
            return key

        def read_flags(_key: str) -> list[dict]:
            if isinstance(definitions, Exception):
                raise definitions
            return definitions

        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = posthog_feature_flags.main(
                env or {}, read_key=read_key, read_flags=read_flags
            )
        return code, out.getvalue()

    def test_matching_flags_pass(self) -> None:
        self.assertEqual(self.run_check([flag("enable-bar"), flag("enable-foo")]), (0, ""))

    def test_an_inactive_flag_counts_as_existing(self) -> None:
        code, _ = self.run_check([flag("enable-bar", active=False), flag("enable-foo")])
        self.assertEqual(code, 0)

    def test_a_declared_key_missing_in_posthog_fails(self) -> None:
        code, out = self.run_check([flag("enable-foo")])
        self.assertEqual(code, 1)
        self.assertIn("1 declared flag(s) missing in PostHog", out)
        self.assertIn("  enable-bar\n", out)

    def test_a_deleted_flag_does_not_count(self) -> None:
        code, out = self.run_check([flag("enable-bar", deleted=True), flag("enable-foo")])
        self.assertEqual(code, 1)
        self.assertIn("  enable-bar\n", out)

    def test_an_undeclared_posthog_flag_passes_with_a_note(self) -> None:
        code, out = self.run_check(
            [flag("enable-bar"), flag("enable-foo"), flag("enable-browser-only", evaluation_runtime="client")]
        )
        self.assertEqual(code, 0)
        self.assertTrue(out.startswith("note: 1 PostHog flag(s) not in"))
        self.assertIn("  enable-browser-only\n", out)

    def test_a_missing_key_fails_and_still_notes_undeclared_flags(self) -> None:
        code, out = self.run_check([flag("enable-foo"), flag("enable-extra")])
        self.assertEqual(code, 1)
        self.assertIn("1 declared flag(s) missing in PostHog", out)
        self.assertIn("  enable-bar\n", out)
        self.assertIn("note: 1 PostHog flag(s) not in", out)
        self.assertIn("  enable-extra\n", out)

    def test_both_directions_are_listed(self) -> None:
        missing, undeclared = posthog_feature_flags.compare(
            {"a", "b", "c"}, [flag("c"), flag("d"), flag("e", deleted=True)]
        )
        self.assertEqual((missing, undeclared), (["a", "b"], ["d"]))

    def test_no_key_locally_skips_with_one_line(self) -> None:
        code, out = self.run_check([], key=None)
        self.assertEqual(code, 0)
        self.assertEqual(len(out.splitlines()), 1)
        self.assertTrue(out.startswith("skipped:"))
        self.assertIn("POSTHOG_FEATURE_FLAGS_SECURE_API_KEY", out)

    def test_no_key_in_ci_fails(self) -> None:
        code, out = self.run_check([], env={"CI": "true"}, key=None)
        self.assertEqual(code, 1)
        self.assertIn("no PostHog key in CI", out)

    def test_no_key_on_a_dependabot_pull_request_skips(self) -> None:
        env = {"CI": "true", "PR_AUTHOR": "dependabot[bot]"}
        code, out = self.run_check([], env=env, key=None)
        self.assertEqual(code, 0)
        self.assertTrue(out.startswith("skipped:"))

    def test_an_unreachable_posthog_fails(self) -> None:
        code, out = self.run_check(urllib.error.URLError("down"))
        self.assertEqual(code, 1)
        self.assertIn("could not read PostHog's flags", out)

    def test_a_doppler_failure_skips_locally_and_names_doppler_in_ci(self) -> None:
        failure = posthog_feature_flags.DopplerError("could not read it from Doppler: 403")
        code, out = self.run_check([], key=failure)
        self.assertEqual(code, 0)
        self.assertTrue(out.startswith("skipped:"))
        code, out = self.run_check([], env={"CI": "true"}, key=failure)
        self.assertEqual(code, 1)
        self.assertIn("Doppler", out)
        self.assertNotIn("PostHog's flags", out)

    def test_a_key_in_the_environment_is_used_without_doppler(self) -> None:
        env = {"POSTHOG_FEATURE_FLAGS_SECURE_API_KEY": " phs_env \n"}
        self.assertEqual(posthog_feature_flags.secure_key(env), "phs_env")


if __name__ == "__main__":
    unittest.main()
