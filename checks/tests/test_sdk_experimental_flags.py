"""sdk_experimental_flags validates `@experimental <flag>` JSDoc tags in packages/sdk."""

import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import sdk_experimental_flags  # noqa: E402

DECLARED = {
    "enable-alpha": {"description": "Alpha.", "default": True},
    "enable-beta": {"description": "Beta.", "default": False},
}


class SdkExperimentalFlags(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "feature-flags.json").write_text(
            json.dumps(DECLARED), encoding="utf-8"
        )
        (self.root / "packages/sdk/src/entities/example").mkdir(parents=True)

    def write_sdk(self, rel: str, content: str) -> None:
        path = self.root / "packages/sdk/src" / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = sdk_experimental_flags.main()
        return code, out.getvalue()

    def test_valid_single_and_multiple_tags_pass(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            export class ExampleNamespace {
              /**
               * Single flag.
               * @experimental enable-alpha
               */
              one() {}

              /**
               * Multiple flags on one method.
               * @experimental enable-alpha
               * @experimental enable-beta
               */
              two() {}
            }
            """,
        )
        self.assertEqual(self.run_check(), (0, ""))

    def test_missing_flag_name_fails(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            export class ExampleNamespace {
              /**
               * Missing flag name.
               * @experimental
               */
              one() {}
            }
            """,
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("requires a feature flag name", out)

    def test_invalid_flag_format_fails(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            export class ExampleNamespace {
              /**
               * Uppercase / extra text.
               * @experimental enable-alpha extra prose
               */
              one() {}

              /**
               * Underscore format.
               * @experimental enable_alpha
               */
              two() {}
            }
            """,
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("single kebab-case feature flag key", out)
        self.assertIn("enable-alpha extra prose", out)
        self.assertIn("enable_alpha", out)

    def test_multiline_prose_after_experimental_fails(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            export class ExampleNamespace {
              /**
               * @experimental enable-alpha
               * Extra prose on the next line that TypeDoc absorbs into the tag.
               */
              one() {}
            }
            """,
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("single kebab-case feature flag key", out)

    def test_undeclared_or_removed_flag_fails(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            export class ExampleNamespace {
              /**
               * Flag removed from feature-flags.json.
               * @experimental enable-removed
               */
              one() {}
            }
            """,
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("enable-removed", out)
        self.assertIn("not declared in feature-flags.json", out)

    def test_duplicate_flag_in_same_comment_fails(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            export class ExampleNamespace {
              /**
               * Duplicate.
               * @experimental enable-alpha
               * @experimental enable-alpha
               */
              one() {}
            }
            """,
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("duplicate @experimental flag", out)

    def test_non_tag_mentions_and_strings_are_ignored(self) -> None:
        self.write_sdk(
            "entities/example/namespace.ts",
            """
            // @experimental not-a-jsdoc-tag
            /* @experimental also-not-jsdoc */
            /**
             * Mentions `@experimental` inline in prose, not as a tag line.
             */
            export const example = `/** @experimental not-a-tag-in-template */`;
            export const text = "/** @experimental not-a-tag-in-string */";
            """,
        )
        self.assertEqual(self.run_check(), (0, ""))

    def test_test_files_are_skipped(self) -> None:
        self.write_sdk(
            "entities/example/namespace.test.ts",
            """
            /** @experimental undeclared-in-test */
            export const fixture = 1;
            """,
        )
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
