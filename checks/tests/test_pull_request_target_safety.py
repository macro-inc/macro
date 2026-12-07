"""pull_request_target_safety fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import shutil
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import pull_request_target_safety  # noqa: E402

HEADER = "# DO NOT EDIT — regenerate with `cargo x workflows` (from the repository root).\n"

TARGET = HEADER + textwrap.dedent(
    """\
    name: gate
    on:
      pull_request_target:
        types:
          - labeled
    jobs:
      gate:
        runs-on: ubuntu-latest
        env:
          HEAD_SHA: ${{ github.event.pull_request.head.sha }}
        steps:
    """
)

PULL_REQUEST = HEADER + textwrap.dedent(
    """\
    name: checks
    on:
      pull_request: {}
    jobs:
      build:
        if: github.event_name != 'pull_request_target'
        runs-on: ubuntu-latest
        steps:
          - uses: actions/checkout@0000000000000000000000000000000000000000
            with:
              ref: ${{ github.event.pull_request.head.sha }}
          - run: cargo build -p connector_service
    """
)


class PullRequestTargetSafety(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)

    def write(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def target(self, steps: str) -> None:
        self.write(".github/workflows/gate.yml", TARGET + textwrap.indent(textwrap.dedent(steps), "      "))

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = pull_request_target_safety.main()
        return code, out.getvalue()

    def test_reading_the_event_and_checking_out_the_base_passes(self) -> None:
        self.target(
            """\
            - uses: actions/checkout@0000000000000000000000000000000000000000
              with:
                persist-credentials: 'false'
            - run: gh api "repos/$GH_REPO/statuses/$HEAD_SHA" -f state=pending
            """
        )
        self.write(".github/workflows/checks.yml", PULL_REQUEST)
        self.assertEqual(self.run_check(), (0, ""))

    def test_checking_out_the_pr_head_fails(self) -> None:
        self.target(
            """\
            - uses: actions/checkout@0000000000000000000000000000000000000000
              with:
                ref: ${{ github.event.pull_request.head.sha }}
            """
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("gate.yml:13: pull_request_target workflow checks out the PR (`ref:", out)

    def test_checking_out_the_fork_repository_fails(self) -> None:
        self.target(
            """\
            - uses: actions/checkout@0000000000000000000000000000000000000000
              with:
                repository: ${{ github.event.pull_request.head.repo.full_name }}
            """
        )
        self.assertEqual(self.run_check()[0], 1)

    def test_fetching_the_pr_in_a_script_fails(self) -> None:
        for script in (
            'gh pr checkout "$PR_NUMBER"',
            'git fetch origin "refs/pull/$PR_NUMBER/merge"',
            'git checkout "$HEAD_SHA"',
        ):
            with self.subTest(script=script):
                self.target(f"- run: {script}\n")
                code, out = self.run_check()
                self.assertEqual(code, 1)
                self.assertIn("fetches or checks out the PR", out)

    def test_building_fails(self) -> None:
        for script in ("cargo build -p connector_service", "nix build .#deploy-service-binaries-connector-service"):
            with self.subTest(script=script):
                self.target(f"- run: {script}\n")
                code, out = self.run_check()
                self.assertEqual(code, 1)
                self.assertIn("builds code", out)

    def test_a_build_in_a_called_workflow_or_action_fails(self) -> None:
        self.target("- uses: ./.github/actions/build\n")
        self.write(
            ".github/actions/build/action.yml",
            "runs:\n  using: composite\n  steps:\n    - run: cargo test -p connector\n      shell: bash\n",
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn(".github/actions/build/action.yml:4:", out)

    def test_an_inline_trigger_counts(self) -> None:
        self.write(".github/workflows/inline.yml", "on: [pull_request_target]\njobs:\n  a:\n    steps:\n      - run: nix develop -c true\n")
        self.assertEqual(self.run_check()[0], 1)


if __name__ == "__main__":
    unittest.main()
