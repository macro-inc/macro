"""service_dir_names fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import service_dir_names  # noqa: E402


class ServiceDirNames(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        self.track("services/good_service/Cargo.toml")

    def track(self, path: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.touch()
        subprocess.run(["git", "-C", str(self.root), "add", path], check=True)

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = service_dir_names.main()
        return code, out.getvalue()

    def test_suffixed_directories_and_files_pass(self) -> None:
        self.track("services/README.md")
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_directory_without_the_suffix_fails(self) -> None:
        self.track("services/foo/Cargo.toml")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("services/foo: rename", out)

    def test_an_untracked_directory_without_the_suffix_passes(self) -> None:
        # A renamed service's leftover node_modules is never tracked.
        (self.root / "services/old-worker/node_modules/pkg").mkdir(parents=True)
        (self.root / "services/old-worker/node_modules/pkg/index.js").touch()
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
