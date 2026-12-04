"""service_dir_names fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import service_dir_names  # noqa: E402


class ServiceDirNames(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "services/good_service").mkdir(parents=True)
        (self.root / "services/legacy").mkdir()
        allowed = mock.patch.object(service_dir_names, "ALLOWED", {"legacy"})
        allowed.start()
        self.addCleanup(allowed.stop)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = service_dir_names.main()
        return code, out.getvalue()

    def test_suffixed_and_allowlisted_directories_pass(self) -> None:
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_directory_without_the_suffix_fails(self) -> None:
        (self.root / "services/foo").mkdir()
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("services/foo: rename", out)

    def test_an_allowlist_entry_for_a_missing_directory_fails(self) -> None:
        (self.root / "services/legacy").rmdir()
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("services/legacy no longer exists", out)


if __name__ == "__main__":
    unittest.main()
