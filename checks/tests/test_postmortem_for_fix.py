"""postmortem_for_fix fails a fix PR that adds no postmortem named for it."""

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import postmortem_for_fix  # noqa: E402

POSTMORTEM = "postmortems/2026/2026-12-02-pr123-keep-team-inputs.md"


def git(*args: str) -> None:
    subprocess.run(
        ["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid", *args],
        check=True,
        stdout=subprocess.DEVNULL,
    )


class PostmortemForFix(unittest.TestCase):
    def setUp(self) -> None:
        self.previous = os.getcwd()
        self.directory = tempfile.TemporaryDirectory()
        os.chdir(self.directory.name)
        git("init", "-q")
        Path("README.md").write_text("base\n")
        Path("removed.md").write_text("base\n")
        git("add", ".")
        git("commit", "-q", "-m", "base")

    def tearDown(self) -> None:
        os.chdir(self.previous)
        self.directory.cleanup()

    def pull_request(self, *paths: str) -> None:
        """Commit `paths` on top of the base, as the PR's changes."""
        for path in paths:
            Path(path).parent.mkdir(parents=True, exist_ok=True)
            Path(path).write_text("change\n")
        git("add", "--all")
        git("commit", "-q", "--allow-empty", "-m", "change")

    def run_check(self, **environment: str) -> tuple[int, str]:
        out = io.StringIO()
        # Only PATH survives, so git still runs but no real PR variable leaks in.
        environment = {"PATH": os.environ["PATH"], **environment}
        with mock.patch.dict("os.environ", environment, clear=True), contextlib.redirect_stdout(out):
            code = postmortem_for_fix.main()
        return code, out.getvalue()

    def run_fix(self, number: str = "123") -> tuple[int, str]:
        return self.run_check(PR_TITLE="fix(teams): keep team inputs", PR_NUMBER=number, PR_BASE="HEAD^1")

    def test_outside_a_pull_request_it_passes(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_pull_request_that_is_not_a_fix_passes(self) -> None:
        self.pull_request("apps/web/src/team.ts")
        self.assertEqual(
            self.run_check(PR_TITLE="feat(teams): add inputs", PR_NUMBER="123", PR_BASE="HEAD^1"),
            (0, ""),
        )

    def test_a_fix_with_its_postmortem_passes(self) -> None:
        self.pull_request("apps/web/src/team.ts", POSTMORTEM)
        self.assertEqual(self.run_fix(), (0, ""))

    def test_a_fix_without_a_postmortem_fails(self) -> None:
        self.pull_request("apps/web/src/team.ts")
        code, out = self.run_fix()
        self.assertEqual(code, 1)
        self.assertIn("pr123", out)

    def test_a_postmortem_named_for_another_pull_request_fails(self) -> None:
        self.pull_request(POSTMORTEM)
        code, _ = self.run_fix("124")
        self.assertEqual(code, 1)

    def test_a_path_with_a_space_ending_in_a_postmortem_name_fails(self) -> None:
        self.pull_request(f"archive {POSTMORTEM}")
        code, _ = self.run_fix()
        self.assertEqual(code, 1)

    def test_a_removed_postmortem_does_not_count(self) -> None:
        Path(POSTMORTEM).parent.mkdir(parents=True)
        Path(POSTMORTEM).write_text("old\n")
        git("add", ".")
        git("commit", "-q", "-m", "old postmortem")
        git("rm", "-q", POSTMORTEM)
        git("commit", "-q", "-m", "remove it")
        code, _ = self.run_fix()
        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
