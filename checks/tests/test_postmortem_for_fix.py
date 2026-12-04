"""postmortem_for_fix fails a fix PR that adds no postmortem named for it."""

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import postmortem_for_fix  # noqa: E402

POSTMORTEM = "postmortems/2026/2026-12-02-pr123-keep-team-inputs.md"


def files(*paths: str) -> str:
    """The file list as the workflow writes it: one JSON string per line."""
    return "\n".join(json.dumps(path) for path in paths) + "\n"


class PostmortemForFix(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.listed = Path(directory.name) / "pr-files.txt"

    def run_check(self, pr_files: str | None = None, **environment: str) -> tuple[int, str]:
        if pr_files is not None:
            self.listed.write_text(pr_files, encoding="utf-8")
            environment["PR_FILES_PATH"] = str(self.listed)
        out = io.StringIO()
        with mock.patch.dict("os.environ", environment, clear=True), contextlib.redirect_stdout(out):
            code = postmortem_for_fix.main()
        return code, out.getvalue()

    def test_outside_a_pull_request_it_passes(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_pull_request_that_is_not_a_fix_passes(self) -> None:
        self.assertEqual(
            self.run_check(PR_TITLE="feat(teams): add inputs", PR_NUMBER="123", pr_files=""),
            (0, ""),
        )

    def test_a_fix_with_its_postmortem_passes(self) -> None:
        self.assertEqual(
            self.run_check(
                PR_TITLE="fix(teams): keep team inputs",
                PR_NUMBER="123",
                pr_files=files("apps/web/src/team.ts", POSTMORTEM),
            ),
            (0, ""),
        )

    def test_a_fix_without_a_postmortem_fails(self) -> None:
        code, out = self.run_check(
            PR_TITLE="fix(teams): keep team inputs", PR_NUMBER="123", pr_files=files("apps/web/src/team.ts")
        )
        self.assertEqual(code, 1)
        self.assertIn("pr123", out)

    def test_a_postmortem_named_for_another_pull_request_fails(self) -> None:
        code, _ = self.run_check(
            PR_TITLE="fix(teams): keep team inputs",
            PR_NUMBER="124",
            pr_files=files(POSTMORTEM),
        )
        self.assertEqual(code, 1)

    def test_a_fix_without_the_file_list_fails(self) -> None:
        code, out = self.run_check(PR_TITLE="fix(teams): keep team inputs", PR_NUMBER="123")
        self.assertEqual(code, 1)
        self.assertIn("PR_FILES_PATH", out)

    def test_a_path_with_a_space_ending_in_a_postmortem_name_fails(self) -> None:
        code, _ = self.run_check(
            PR_TITLE="fix(teams): keep team inputs",
            PR_NUMBER="123",
            pr_files=files(f"archive {POSTMORTEM}"),
        )
        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
