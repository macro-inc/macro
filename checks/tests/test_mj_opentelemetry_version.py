"""mj_opentelemetry_version fails on the mistakes it guards against, in a throwaway tree."""

import contextlib
import io
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import mj_opentelemetry_version  # noqa: E402


def lock(**packages: str) -> str:
    entries = "".join(f'\n[[package]]\nname = "{name}"\nversion = "{version}"\n' for name, version in packages.items())
    return "version = 4\n" + entries


class MjOpentelemetryVersion(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "tooling/mj").mkdir(parents=True)
        (self.root / "Cargo.lock").write_text(lock(opentelemetry="0.31.0", opentelemetry_sdk="0.31.0", serde="1.0.0"))

    def write_mj(self, **packages: str) -> None:
        (self.root / "tooling/mj/Cargo.lock").write_text(lock(**packages))

    def run_check(self) -> tuple[int, str]:
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = mj_opentelemetry_version.main()
        return code, out.getvalue()

    def test_matching_versions_pass(self) -> None:
        self.write_mj(opentelemetry="0.31.0", opentelemetry_sdk="0.31.0", serde="1.0.9")
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_drifted_version_fails(self) -> None:
        self.write_mj(opentelemetry="0.32.0", opentelemetry_sdk="0.31.0")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("opentelemetry 0.32.0, but the root workspace locks 0.31.0", out)

    def test_a_crate_the_workspace_does_not_use_fails(self) -> None:
        self.write_mj(opentelemetry="0.31.0", **{"opentelemetry-stdout": "0.31.0"})
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("opentelemetry-stdout is not in the root workspace", out)


if __name__ == "__main__":
    unittest.main()
