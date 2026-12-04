"""postmortem_for_fix fails a fix PR that adds no postmortem named for it."""

import contextlib
import io
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import postmortem_for_fix  # noqa: E402

POSTMORTEM = "postmortems/2026/2026-12-02-pr123-keep-team-inputs.md"


class PostmortemForFix(unittest.TestCase):
    def run_check(self, **environment: str) -> tuple[int, str]:
        out = io.StringIO()
        with mock.patch.dict("os.environ", environment, clear=True), contextlib.redirect_stdout(out):
            code = postmortem_for_fix.main()
        return code, out.getvalue()

    def test_outside_a_pull_request_it_passes(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_pull_request_that_is_not_a_fix_passes(self) -> None:
        self.assertEqual(
            self.run_check(PR_TITLE="feat(teams): add inputs", PR_NUMBER="123", PR_FILES=""),
            (0, ""),
        )

    def test_a_fix_with_its_postmortem_passes(self) -> None:
        self.assertEqual(
            self.run_check(
                PR_TITLE="fix(teams): keep team inputs",
                PR_NUMBER="123",
                PR_FILES=f"apps/web/src/team.ts\n{POSTMORTEM}",
            ),
            (0, ""),
        )

    def test_a_fix_without_a_postmortem_fails(self) -> None:
        code, out = self.run_check(
            PR_TITLE="fix(teams): keep team inputs", PR_NUMBER="123", PR_FILES="apps/web/src/team.ts"
        )
        self.assertEqual(code, 1)
        self.assertIn("pr123", out)

    def test_a_postmortem_named_for_another_pull_request_fails(self) -> None:
        code, _ = self.run_check(
            PR_TITLE="fix(teams): keep team inputs",
            PR_NUMBER="124",
            PR_FILES=POSTMORTEM,
        )
        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
