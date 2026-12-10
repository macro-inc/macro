"""phone_metadata_version fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import phone_metadata_version  # noqa: E402

LOCK = '{{\n  "packages": {{\n    "libphonenumber-js": ["libphonenumber-js@{version}", "", {{}}, "sha512-x"],\n  }}\n}}\n'
MANIFEST = '[package]\nname = "phone_number"\n\n[package.metadata.libphonenumber-js]\nversion = "{version}"\n'


class PhoneMetadataVersion(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "crates/types/primitives/phone_number").mkdir(parents=True)
        self.write(lock="1.13.18", manifest=MANIFEST.format(version="1.13.18"))

    def write(self, *, lock: str, manifest: str) -> None:
        (self.root / "bun.lock").write_text(LOCK.format(version=lock))
        (self.root / "crates/types/primitives/phone_number/Cargo.toml").write_text(manifest)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = phone_metadata_version.main()
        return code, out.getvalue()

    def test_matching_versions_pass(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_libphonenumber_bump_without_a_new_copy_fails(self) -> None:
        self.write(lock="1.14.0", manifest=MANIFEST.format(version="1.13.18"))
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("comes from libphonenumber-js 1.13.18 but bun.lock installs 1.14.0", out)

    def test_a_manifest_without_the_version_fails(self) -> None:
        self.write(lock="1.13.18", manifest='[package]\nname = "phone_number"\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("comes from libphonenumber-js None", out)

    def test_a_lock_without_libphonenumber_fails(self) -> None:
        (self.root / "bun.lock").write_text('{\n  "packages": {}\n}\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("found none", out)
