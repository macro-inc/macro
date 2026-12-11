"""feature_flag_readers derives readers from code and refuses reader claims.

`problems` gets the declarations and reader set directly; `read_keys` runs
`git grep` in a temporary repository.
"""

import contextlib
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import feature_flag_readers  # noqa: E402


def declare(*keys: str, description: str = "Foo.") -> dict:
    return {key: {"description": description, "default": False} for key in keys}


class Problems(unittest.TestCase):
    def test_read_and_listed_unread_pass(self) -> None:
        self.assertEqual(
            feature_flag_readers.problems(
                declare("enable-a", "enable-b"), {"enable-a"}, frozenset({"enable-b"})
            ),
            [],
        )

    def test_a_key_nobody_reads_fails(self) -> None:
        [line] = feature_flag_readers.problems(declare("enable-a"), set(), frozenset())
        self.assertIn("enable-a: no code reads it", line)

    def test_an_unread_key_that_gained_a_reader_fails(self) -> None:
        [line] = feature_flag_readers.problems(
            declare("enable-a"), {"enable-a"}, frozenset({"enable-a"})
        )
        self.assertIn("code reads it now", line)

    def test_an_unread_key_no_longer_declared_fails(self) -> None:
        [line] = feature_flag_readers.problems({}, set(), frozenset({"enable-a"}))
        self.assertIn("no longer declared", line)

    def test_a_reader_claim_in_a_description_fails(self) -> None:
        for claim in ("Declared from PostHog; not read by code.", "Unused.", "No reader yet."):
            [line] = feature_flag_readers.problems(
                declare("enable-a", description=claim), {"enable-a"}, frozenset()
            )
            self.assertIn("claims whether code reads", line)

    def test_not_ready_is_not_a_reader_claim(self) -> None:
        self.assertEqual(
            feature_flag_readers.problems(
                declare("enable-a", description="Templates are not ready."),
                {"enable-a"},
                frozenset(),
            ),
            [],
        )


class ReadKeys(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)

    def write(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def test_reads_come_from_flag_interfaces_outside_tests(self) -> None:
        self.write("crates/a/src/lib.rs", "const F: Flag = feature_flags_core::flags::ENABLE_RUST;\n")
        self.write("crates/a/src/test.rs", "feature_flags_core::flags::ENABLE_RUST_TEST;\n")
        self.write("apps/web/src/a.ts", "defineFlag({ key: 'enable-web' });\nconst f: FlagKey = 'enable-typed';\n")
        self.write("apps/web/src/b.ts", "// behind `enable-comment`\nsource('enable-plain');\n")
        self.write("apps/web/src/a.test.ts", "defineFlag({ key: 'enable-web-test' });\n")
        self.write("packages/p/x.tsx", "defineFlag({ key: \"enable-package\" });\n")
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        with contextlib.chdir(self.root):
            read = feature_flag_readers.read_keys()
        self.assertEqual(
            read, {"enable-rust", "enable-web", "enable-typed", "enable-package"}
        )


if __name__ == "__main__":
    unittest.main()
