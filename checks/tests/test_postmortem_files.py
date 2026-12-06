"""postmortem_files fails a postmortem whose name or frontmatter breaks the format."""

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import postmortem_files  # noqa: E402

NAME = "postmortems/2026/2026-12-02-pr123-keep-team-inputs.md"

POSTMORTEM = """---
pr: 123
title: "fix(teams): keep team inputs"
date: 2026-12-02
area: "teams"
crates:
  - "web"
paths:
  - "apps/web/src/team.ts"
severity: user-facing
source: written
---

# fix(teams): keep team inputs

[#123](https://github.com/macro-inc/macro/pull/123), merged 2026-12-02.

## Symptom

Dates are written `YYYY-MM-DD` in the import.
"""


class PostmortemFiles(unittest.TestCase):
    def setUp(self) -> None:
        self.previous = os.getcwd()
        self.directory = tempfile.TemporaryDirectory()
        os.chdir(self.directory.name)
        self.write("postmortems/README.md", "# Postmortems\n")
        self.write("postmortems/TEMPLATE.md", "---\npr: 0\n---\n")

    def tearDown(self) -> None:
        os.chdir(self.previous)
        self.directory.cleanup()

    def write(self, path: str, text: str) -> None:
        Path(path).parent.mkdir(parents=True, exist_ok=True)
        Path(path).write_text(text)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = postmortem_files.main()
        return code, out.getvalue()

    def assert_fails(self, path: str, text: str, message: str) -> None:
        self.write(path, text)
        code, out = self.run_check()
        self.assertEqual(code, 1, out)
        self.assertIn(message, out)

    def test_a_well_formed_postmortem_passes(self) -> None:
        self.write(NAME, POSTMORTEM)
        self.assertEqual(self.run_check(), (0, ""))

    def test_empty_lists_pass(self) -> None:
        text = POSTMORTEM.replace('crates:\n  - "web"\n', "crates: []\n")
        self.write(NAME, text.replace("source: written\n", "source: written\npaths_total: 140\n"))
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_file_outside_a_year_folder_fails(self) -> None:
        self.assert_fails("postmortems/2026-12-02-pr123-keep-team-inputs.md", POSTMORTEM, "name it")

    def test_a_name_without_the_pr_fails(self) -> None:
        self.assert_fails("postmortems/2026/2026-12-02-keep-team-inputs.md", POSTMORTEM, "name it")

    def test_an_uppercase_slug_fails(self) -> None:
        self.assert_fails("postmortems/2026/2026-12-02-pr123-Keep-Team.md", POSTMORTEM, "name it")

    def test_a_date_that_is_not_real_fails(self) -> None:
        self.assert_fails(
            "postmortems/2026/2026-02-30-pr123-keep-team-inputs.md", POSTMORTEM, "is not a real date"
        )

    def test_a_folder_for_another_year_fails(self) -> None:
        self.assert_fails("postmortems/2025/2026-12-02-pr123-keep-team-inputs.md", POSTMORTEM, "in folder 2025/")

    def test_no_frontmatter_fails(self) -> None:
        self.assert_fails(NAME, "# fix(teams): keep team inputs\n", "no frontmatter")

    def test_unclosed_frontmatter_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("---\n\n#", "\n#"), "no closing")

    def test_a_missing_key_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("source: written\n", ""), "frontmatter lacks source")

    def test_an_unknown_key_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("severity:", "severty:"), "unknown key `severty`")

    def test_a_duplicate_key_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("source: written\n", "source: written\nsource: written\n"), "duplicate")

    def test_a_line_that_is_not_a_key_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace('area: "teams"', "area teams"), "expected `key: value`")

    def test_a_bad_quoted_string_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace('area: "teams"', 'area: "teams'), "bad quoted string")

    def test_an_unquoted_sentence_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace('area: "teams"', "area: two words"), "plain word")

    def test_a_list_written_as_a_scalar_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace('crates:\n  - "web"', 'crates: "web"'), "`crates` is a list")

    def test_a_crate_that_is_a_number_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace('  - "web"', "  - 123"), "`crates` items")

    def test_a_path_that_is_a_number_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace('  - "apps/web/src/team.ts"', "  - 123"), "`paths` items")

    def test_a_pr_that_is_not_a_number_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("pr: 123", 'pr: "123"'), "`pr` is not a number")

    def test_a_pr_that_does_not_match_the_name_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("pr: 123", "pr: 124"), "does not match pr123")

    def test_a_date_that_does_not_match_the_name_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("date: 2026-12-02", "date: 2026-12-03"), "does not match 2026-12-02")

    def test_an_unknown_severity_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("severity: user-facing", "severity: high"), "`severity: high`")

    def test_an_unknown_source_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("source: written", "source: manual"), "`source: manual`")

    def test_the_placeholder_pr_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("pr: 123", "pr: 0"), "`pr: 0`")

    def test_the_placeholder_date_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("date: 2026-12-02", "date: YYYY-MM-DD"), "`date: YYYY-MM-DD`")

    def test_the_placeholder_title_fails(self) -> None:
        self.assert_fails(
            NAME,
            POSTMORTEM.replace("fix(teams): keep team inputs", "fix(scope): summary, as the PR title"),
            "`fix(scope): summary`",
        )

    def test_the_placeholder_merge_date_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("merged 2026-12-02", "merged YYYY-MM-DD"), "`merged YYYY-MM-DD`")

    def test_the_placeholder_pr_link_fails(self) -> None:
        self.assert_fails(NAME, POSTMORTEM.replace("/pull/123)", "/pull/0)"), "`/pull/0)`")


if __name__ == "__main__":
    unittest.main()
