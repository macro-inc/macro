"""pattern_skills fails a pattern skill that doesn't parse and a pattern list that drifts."""

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import pattern_skills  # noqa: E402

INDEX = """---
name: pattern-pattern
description: "How shared patterns are kept here."
---

# Pattern pattern

## Index

| Skill | Covers |
| --- | --- |
| [pattern-pattern](../pattern-pattern/SKILL.md) | This index |
| [pattern-queues](../pattern-queues/SKILL.md) | SQS jobs and Kafka events |

## Rules

| [pattern-elsewhere](../pattern-elsewhere/SKILL.md) | Outside the index |
"""

ROOT = """# Repository guide

- **Backend:** Skills: `pattern-elsewhere`
- **Pattern skills** (`pattern-<topic>`): pattern,
  queues.
- **CI:** `git` skill
"""

QUEUES = """---
name: pattern-queues
description: "How queues work here: SQS jobs, #[sqlx::test] fixtures and Kafka. Load before adding a queue."
---

# Queues pattern
"""


class PatternSkills(unittest.TestCase):
    def setUp(self) -> None:
        self.previous = os.getcwd()
        self.pending = pattern_skills.PENDING
        pattern_skills.PENDING = set()
        self.directory = tempfile.TemporaryDirectory()
        os.chdir(self.directory.name)
        self.write("CLAUDE.md", ROOT)
        self.write(".agents/skills/pattern-pattern/SKILL.md", INDEX)
        self.write(".agents/skills/pattern-queues/SKILL.md", QUEUES)

    def tearDown(self) -> None:
        pattern_skills.PENDING = self.pending
        os.chdir(self.previous)
        self.directory.cleanup()

    def write(self, path: str, text: str) -> None:
        Path(path).parent.mkdir(parents=True, exist_ok=True)
        Path(path).write_text(text)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = pattern_skills.main()
        return code, out.getvalue()

    def add_redis(self) -> None:
        self.write(
            ".agents/skills/pattern-redis/SKILL.md",
            '---\nname: pattern-redis\ndescription: "How Redis is used here."\n---\n',
        )

    def test_valid_skills_pass(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_folded_and_single_quoted_descriptions_parse(self) -> None:
        self.write(
            ".agents/skills/pattern-queues/SKILL.md",
            "---\nname: pattern-queues\ndescription: >-\n  How queues work: SQS.\n  Load before adding one.\n---\n",
        )
        self.assertEqual(self.run_check(), (0, ""))
        self.write(
            ".agents/skills/pattern-queues/SKILL.md",
            "---\nname: 'pattern-queues'\ndescription: 'It''s how queues work: SQS.'\n---\n",
        )
        self.assertEqual(self.run_check(), (0, ""))

    def test_plain_description_with_a_comment_fails(self) -> None:
        self.write(
            ".agents/skills/pattern-queues/SKILL.md",
            "---\nname: pattern-queues\ndescription: Tests use #[sqlx::test] and fixtures.\n---\n",
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("starts a comment; quote it", out)

    def test_plain_description_with_a_colon_fails(self) -> None:
        self.write(
            ".agents/skills/pattern-queues/SKILL.md",
            "---\nname: pattern-queues\ndescription: How queues work here: SQS and Kafka.\n---\n",
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("contains `: `; quote it", out)

    def test_bad_double_quoted_string_fails(self) -> None:
        self.write(
            ".agents/skills/pattern-queues/SKILL.md",
            '---\nname: pattern-queues\ndescription: "say "flag it" here"\n---\n',
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("bad double-quoted string", out)

    def test_missing_frontmatter_fails(self) -> None:
        self.write(".agents/skills/pattern-queues/SKILL.md", "# Queues pattern\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("no frontmatter", out)

    def test_name_must_match_directory(self) -> None:
        self.write(
            ".agents/skills/pattern-queues/SKILL.md",
            '---\nname: queues-pattern\ndescription: "How queues work here."\n---\n',
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("does not match its directory pattern-queues", out)

    def test_empty_description_fails(self) -> None:
        self.write(".agents/skills/pattern-queues/SKILL.md", '---\nname: pattern-queues\ndescription: ""\n---\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("`description` is missing or empty", out)

    def test_new_skill_missing_from_both_lists_fails(self) -> None:
        self.add_redis()
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("Index: missing pattern-redis", out)
        self.assertIn("bullet: missing pattern-redis", out)

    def test_new_skill_in_only_one_list_fails(self) -> None:
        self.add_redis()
        self.write(".agents/skills/pattern-pattern/SKILL.md", INDEX.replace(
            "| [pattern-queues]", "| [pattern-redis](../pattern-redis/SKILL.md) | Redis |\n| [pattern-queues]"
        ))
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertNotIn("Index: missing pattern-redis", out)
        self.assertIn("bullet: missing pattern-redis", out)

    def test_list_naming_a_deleted_skill_fails(self) -> None:
        self.write("CLAUDE.md", ROOT.replace("queues.", "queues, gone."))
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("lists pattern-gone, which has no .agents/skills/pattern-gone/", out)

    def test_rows_outside_the_index_and_the_bullet_do_not_count(self) -> None:
        self.write(
            ".agents/skills/pattern-elsewhere/SKILL.md",
            '---\nname: pattern-elsewhere\ndescription: "Somewhere else."\n---\n',
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("Index: missing pattern-elsewhere", out)
        self.assertIn("bullet: missing pattern-elsewhere", out)

    def test_pending_skill_must_be_listed_without_its_directory(self) -> None:
        pattern_skills.PENDING = {"pattern-rpc"}
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("Index: missing pattern-rpc", out)
        self.write(".agents/skills/pattern-pattern/SKILL.md", INDEX.replace(
            "| [pattern-queues]", "| `pattern-rpc` | Service calls |\n| [pattern-queues]"
        ))
        self.write("CLAUDE.md", ROOT.replace("queues.", "queues, rpc."))
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
