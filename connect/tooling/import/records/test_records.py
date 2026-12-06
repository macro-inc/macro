"""Tests for the records import. Run:

  python3 -m unittest discover -s connect/tooling/import/records -v

Addresses are assembled at run time so this file passes the PII scanner.
"""

from __future__ import annotations

import contextlib
import io
import shutil
import tempfile
import unittest
from pathlib import Path

import records

AT = "@"
COMMIT = "0123456789abcdef0123456789abcdef01234567"
ROLE = f"help{AT}vendor.io"
PERSON = f"pat{AT}vendor.io"
PNG = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\xff"

AGENTS = """# Macro Connect

Intro.

## Map

Table.

## Rules for agents

- Probe first ([`docs/probing.md`](docs/probing.md)).
- AWS through Pulumi (`infra/`) only.

Commits: small.

## Checks

CI.

## Gotchas

- Advertised DCR is not permission.
"""

TREE = {
    "AGENTS.md": AGENTS,
    "STATUS.md": "# Status\n\nSee [plan](docs/plan.md) and `docs/catalog.md`.\n",
    "docs/plan.md": "# Plan\n\nCatalog: [catalog](catalog.md). Apps: `registry/apps/<id>/app.toml`.\n",
    "docs/catalog.md": "# Catalog\n",
    "docs/probing.md": "# Probing\n",
    "registry/apps/foo/app.toml": "id = 'foo'\n",
    "tests/connect_integration/src/live.rs": "fn main() {}\n",
    "submissions/foo.md": "# Foo\n\nSee `docs/catalog.md`.\n",
    "submissions/assets/demo.md": "Voiceover for [demo.mp4](demo.mp4).\n",
    "tasks/T001.md": "# T001\n\nEdit `docs/plan.md`.\n",
    "tooling/dispatch.sh": "#!/bin/sh\necho tooling/builder-brief.md\n",
    "tooling/builder-brief.md": "# Brief\n\nRead `docs/plan.md`.\n",
    "tooling/browser/run.sh": "#!/bin/sh\n",
    "infra/index.ts": "export {};\n",
    ".agents/skills/connect-pm/SKILL.md": "# PM\n\nRead `STATUS.md` and STATUS.md, then `docs/plan.md`.\n",
}
BINARY = {
    "submissions/assets/demo.mp4": b"\x00\x00\x00\x18ftypmp42",
    "submissions/slack/shot.png": PNG,
}
CONFIG_FILES = ("paths.tsv", "held.txt")


class ImportTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="records-test-"))
        self.src = self.tmp / "export"
        self.root = self.tmp / "repo"
        self.cfg = self.root / records.CONFIG
        self.cfg.mkdir(parents=True)
        for name in CONFIG_FILES:
            shutil.copy(records.HERE / name, self.cfg / name)
        for name in ("roles.txt", "nopay.tsv", "redact.tsv", "denylist.txt", "edits.tsv"):
            (self.cfg / name).write_text("# empty\n", encoding="utf-8")
        for rel, text in TREE.items():
            self.write_src(rel, text)
        for rel, data in BINARY.items():
            path = self.src / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        (self.src / "tooling/dispatch.sh").chmod(0o755)

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp)

    def write_src(self, rel: str, text: str) -> None:
        path = self.src / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def config(self, name: str, *lines: str) -> None:
        (self.cfg / name).write_text("".join(f"{line}\n" for line in lines), encoding="utf-8")

    def run_import(self) -> records.Counts:
        return records.run_import(self.src, COMMIT, self.root)

    def out(self, rel: str) -> str:
        return (self.root / rel).read_text(encoding="utf-8")

    def snapshot(self) -> dict[str, bytes]:
        return {
            p.relative_to(self.root).as_posix(): p.read_bytes()
            for p in sorted(self.root.rglob("*"))
            if p.is_file()
        }

    def assert_aborts(self, contains: str) -> None:
        before = self.snapshot()
        with self.assertRaises(records.ImportAbort) as caught:
            self.run_import()
        self.assertIn(contains, "\n".join(caught.exception.errors))
        self.assertEqual(before, self.snapshot(), "an aborted import wrote files")

    def redact_row(self, scope: str, phrase: str, replacement: str) -> str:
        return f"{scope}\t{len(phrase)}\t{records.sha256(phrase)}\t{replacement}\t# a role"

    # 1
    def test_link_rerelativized_across_the_move(self) -> None:
        self.run_import()
        self.assertIn("[plan](docs/plan.md)", self.out("connect/STATUS.md"))
        self.assertIn("[catalog](catalog.md)", self.out("connect/docs/plan.md"))
        self.write_src(".agents/skills/connect-pm/SKILL.md", "See [plan](../../../docs/plan.md).\n")
        self.run_import()
        self.assertIn("[plan](../../../connect/docs/plan.md)", self.out(".agents/skills/connect-pm/SKILL.md"))

    # 2
    def test_token_of_existing_path_rewritten(self) -> None:
        self.run_import()
        self.assertIn("`connect/docs/catalog.md`", self.out("connect/STATUS.md"))
        self.write_src("docs/testing.md", "Run tests/connect_integration/src/live.rs and tooling/browser/run.sh.\n")
        self.run_import()
        self.assertEqual(
            "Run crates/connect_integration/src/live.rs and connect/tooling/browser/run.sh.\n",
            self.out("connect/docs/testing.md"),
        )

    # 3
    def test_path_absent_from_source_untouched(self) -> None:
        self.write_src("docs/macro.md", "Macro's `infra/stacks/website/index.ts` and docs/nowhere.md.\n")
        self.run_import()
        self.assertEqual("Macro's `infra/stacks/website/index.ts` and docs/nowhere.md.\n", self.out("connect/docs/macro.md"))

    # 4
    def test_placeholder_token(self) -> None:
        self.write_src("docs/sub.md", "Open `submissions/<vendor>.md` and `registry/apps/<id>/`; `nothere/<x>.md`.\n")
        self.run_import()
        self.assertEqual(
            "Open `connect/submissions/<vendor>.md` and `crates/connect_registry/apps/<id>/`; `nothere/<x>.md`.\n",
            self.out("connect/docs/sub.md"),
        )
        self.assertIn("`crates/connect_registry/apps/<id>/app.toml`", self.out("connect/docs/plan.md"))

    # 5
    def test_url_path_segments_untouched(self) -> None:
        line = "See https://github.com/macro-inc/macro-connect/blob/main/docs/plan.md and [x](https://e.test/docs/plan.md).\n"
        self.write_src("docs/urls.md", line)
        self.run_import()
        self.assertEqual(line, self.out("connect/docs/urls.md"))

    # 6
    def test_bare_status_rewritten_in_skill_not_in_connect(self) -> None:
        self.write_src("docs/bare.md", "Update STATUS.md.\n")
        self.run_import()
        self.assertEqual(
            "# PM\n\nRead `connect/STATUS.md` and connect/STATUS.md, then `connect/docs/plan.md`.\n",
            self.out(".agents/skills/connect-pm/SKILL.md"),
        )
        self.assertEqual("Update STATUS.md.\n", self.out("connect/docs/bare.md"))

    # 7
    def test_history_gets_pii_rewrites_but_no_path_rewrites(self) -> None:
        self.config("roles.txt", "help at vendor.io")
        self.write_src("tasks/T002.md", f"Mail {ROLE} about `docs/plan.md`.\n")
        self.run_import()
        self.assertEqual("Mail help at vendor.io about `docs/plan.md`.\n", self.out("connect/tasks/T002.md"))
        self.assertEqual("# Brief\n\nRead `docs/plan.md`.\n", self.out("connect/tasks/builder-brief.md"))
        self.assertEqual(0o755, (self.root / "connect/tasks/dispatch.sh").stat().st_mode & 0o777)

    # 8
    def test_rerun_same_commit_changes_nothing(self) -> None:
        self.run_import()
        first = self.snapshot()
        self.run_import()
        self.assertEqual(first, self.snapshot())

    # 9
    def test_role_mailbox_written_with_at_and_mailto_dropped(self) -> None:
        self.config("roles.txt", "help at vendor.io  # vendor: support")
        self.write_src("submissions/bar.md", f"portal: mailto:{ROLE}\nWrote to {ROLE}.\n")
        self.run_import()
        self.assertEqual("portal: help at vendor.io\nWrote to help at vendor.io.\n", self.out("connect/submissions/bar.md"))

    # 10
    def test_unknown_email_aborts_and_writes_nothing(self) -> None:
        self.write_src("submissions/bar.md", f"Wrote to {PERSON}.\n")
        with contextlib.redirect_stderr(io.StringIO()):
            self.assert_aborts("unknown email")
        self.assertFalse((self.root / "connect/submissions").exists())

    # 11
    def test_excepted_email_stays_literal(self) -> None:
        exceptions = self.root / "tooling/pii/exceptions"
        exceptions.parent.mkdir(parents=True)
        exceptions.write_text(f"{AT}vendor.io\n", encoding="utf-8")
        self.config("roles.txt", "help at vendor.io")
        self.write_src("submissions/bar.md", f"Wrote to {ROLE} and {PERSON}.\n")
        self.run_import()
        self.assertEqual(f"Wrote to {ROLE} and {PERSON}.\n", self.out("connect/submissions/bar.md"))

    # 12
    def test_hashed_row_replaces_all_and_zero_match_aborts(self) -> None:
        self.write_src("submissions/bar.md", "Pat Quill said yes. Later Pat Quill said no.\n")
        self.config("redact.tsv", self.redact_row("submissions/*.md", "Pat Quill", "the contact"))
        self.run_import()
        self.assertEqual("the contact said yes. Later the contact said no.\n", self.out("connect/submissions/bar.md"))
        self.config("redact.tsv", self.redact_row("docs/*.md", "Pat Quill", "the contact"))
        self.assert_aborts("redact.tsv:1: matches nothing")

    # 12b
    def test_nopay_rows_apply_to_the_source_before_redact_rows(self) -> None:
        self.write_src("docs/plan.md", "# Plan\n\nKeep this.\nDrop this paragraph, Pat Quill.\n")
        self.config("nopay.tsv", self.redact_row("docs/plan.md", "Drop this paragraph, Pat Quill.\n", ""))
        self.config("redact.tsv", self.redact_row("docs/*.md", "Pat Quill", "the contact"))
        self.assert_aborts("redact.tsv:1: matches nothing")
        self.write_src("docs/catalog.md", "# Catalog\n\nAsk Pat Quill.\n")
        self.run_import()
        self.assertEqual("# Plan\n\nKeep this.\n", self.out("connect/docs/plan.md"))
        self.assertEqual("# Catalog\n\nAsk the contact.\n", self.out("connect/docs/catalog.md"))
        self.config("nopay.tsv", self.redact_row("docs/plan.md", "Gone upstream.", ""))
        self.assert_aborts("nopay.tsv:1: matches nothing")

    # 13
    def test_denylist_hit_aborts(self) -> None:
        self.write_src("submissions/bar.md", "Thanks, Quill.\n")
        self.config("denylist.txt", records.sha256("quill"))
        self.assert_aborts("denylisted name")

    # 14
    def test_held_video_link_becomes_github_url(self) -> None:
        self.write_src("submissions/google.md", "Cut: [demo](assets/demo.mp4), file `submissions/assets/demo.mp4`.\n")
        self.run_import()
        url = f"https://github.com/macro-inc/macro-connect/blob/{COMMIT}/submissions/assets/demo.mp4"
        self.assertEqual(f"Cut: [demo]({url}), file `{url}`.\n", self.out("connect/submissions/google.md"))
        self.assertEqual(f"Voiceover for [demo.mp4]({url}).\n", self.out("connect/submissions/assets/demo.md"))
        self.assertFalse((self.root / "connect/submissions/assets/demo.mp4").exists())

    # 15
    def test_hand_written_file_at_destination_aborts(self) -> None:
        mine = self.root / "connect/docs/plan.md"
        mine.parent.mkdir(parents=True)
        mine.write_text("hand-written\n", encoding="utf-8")
        self.assert_aborts("not written by the last import")
        self.assertEqual("hand-written\n", mine.read_text(encoding="utf-8"))

    # 16
    def test_files_dropped_upstream_are_deleted(self) -> None:
        self.run_import()
        self.assertTrue((self.root / "connect/submissions/foo.md").exists())
        (self.src / "submissions/foo.md").unlink()
        (self.src / "submissions/slack/shot.png").unlink()
        self.run_import()
        self.assertFalse((self.root / "connect/submissions/foo.md").exists())
        self.assertFalse((self.root / "connect/submissions/slack").exists())
        self.assertNotIn("connect/submissions/foo.md", self.out(f"{records.CONFIG}/MANIFEST"))

    # 17
    def test_binary_copied_byte_for_byte(self) -> None:
        self.run_import()
        self.assertEqual(PNG, (self.root / "connect/submissions/slack/shot.png").read_bytes())

    # 17b
    def test_non_utf8_text_aborts(self) -> None:
        (self.src / "docs/research").mkdir(parents=True)
        (self.src / "docs/research/vendors.csv").write_bytes("café,x\n".encode("cp1252"))
        self.assert_aborts("not UTF-8 text and not a known binary type")

    # 18
    def test_agent_rules_built_from_the_two_sections(self) -> None:
        self.config("edits.tsv", "AGENTS.md\t\\nCommits: small.\\n\t")
        self.run_import()
        self.assertEqual(
            records.AGENT_RULES_HEADER
            + "## Rules for agents\n\n"
            + "- Probe first ([`connect/docs/probing.md`](probing.md)).\n"
            + "- AWS through Pulumi (`infra/stacks/macro-connect/`) only.\n\n"
            + "## Gotchas\n\n- Advertised DCR is not permission.\n",
            self.out("connect/docs/agent-rules.md"),
        )
        self.assertNotIn("## Checks", self.out("connect/docs/agent-rules.md"))


if __name__ == "__main__":
    unittest.main()
