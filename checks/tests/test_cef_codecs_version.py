"""cef_codecs_version fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import cef_codecs_version  # noqa: E402

LOCK = 'version = 4\n\n[[package]]\nname = "cef"\nversion = "151.8.1+{cef}"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\n'


class CefCodecsVersion(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "apps/web/tauri/desktop-cef").mkdir(parents=True)
        self.write(lock="151.3.24", manifest={"cefVersion": "151.3.24+g2384915+chromium-151.0.7922.174"})

    def write(self, *, lock: str, manifest: object) -> None:
        (self.root / "apps/web/tauri/desktop-cef/Cargo.lock").write_text(LOCK.format(cef=lock))
        (self.root / "apps/web/tauri/desktop-cef/cef-codecs.json").write_text(json.dumps(manifest))

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = cef_codecs_version.main()
        return code, out.getvalue()

    def test_matching_versions_pass(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_cef_bump_without_a_new_manifest_fails(self) -> None:
        self.write(lock="152.0.1", manifest={"cefVersion": "151.3.24+g2384915+chromium-151.0.7922.174"})
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("loads CEF 152.0.1 but cef-codecs.json pins 151.3.24", out)

    def test_a_manifest_without_a_version_fails(self) -> None:
        self.write(lock="151.3.24", manifest={"assets": {}})
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("no readable `cefVersion`", out)


if __name__ == "__main__":
    unittest.main()
