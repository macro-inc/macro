"""native_build_inputs fails on the mistakes it guards against, in a throwaway Git tree."""

import contextlib
import io
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import native_build_inputs  # noqa: E402

LINUX_LIST = "          ../static_assets/schema.graphql\n"

NIX = """{{
      tauri = crane-tauri.lib.buildTauriApp {{ inherit pkgs craneLib; }} {{
        extraFileset = lib.fileset.unions [
{linux}        ];
      }};
      cefAppSrc = lib.fileset.toSource {{
        root = ../.;
        fileset = lib.fileset.unions [
          cefCargoSources
          # Crates read their SQL with `include_str!`.
          ../crates
          ../apps/web/tauri
        ];
      }};
}}
"""

FILES = {
    "apps/web/tauri/Cargo.toml": '[workspace]\nmembers = ["src-tauri"]\n',
    "apps/web/tauri/Cargo.lock": (
        'version = 4\n\n[[package]]\nname = "app"\nversion = "0.1.0"\n\n'
        '[[package]]\nname = "cache-core"\nversion = "0.1.0"\n\n'
        '[[package]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\n'
    ),
    "apps/web/tauri/src-tauri/Cargo.toml": (
        '[package]\nname = "app"\n\n[dependencies]\ncache-core = { path = "../../../../crates/client/cache-core" }\n'
        'serde = "1"\n\n[dev-dependencies]\ntest-only = { path = "../../../../crates/test-only" }\n'
    ),
    "apps/web/tauri/src-tauri/src/main.rs": "fn main() {}\n",
    "apps/web/tauri/desktop-cef/Cargo.toml": (
        '[package]\nname = "macro-desktop-cef"\n\n[dependencies]\napp = { path = "../src-tauri" }\n'
    ),
    "apps/web/tauri/desktop-cef/Cargo.lock": (
        'version = 4\n\n[[package]]\nname = "app"\nversion = "0.1.0"\n\n'
        '[[package]]\nname = "cache-core"\nversion = "0.1.0"\n\n'
        '[[package]]\nname = "macro-desktop-cef"\nversion = "0.1.0"\n'
    ),
    "apps/web/tauri/desktop-cef/src/main.rs": "fn main() {}\n",
    "crates/client/cache-core/Cargo.toml": '[package]\nname = "cache-core"\n',
    "crates/client/cache-core/src/lib.rs": (
        'const SCHEMA: &[u8] = include_bytes!("schema_change/unrecorded.schema");\n'
        "// include_str!(\"commented/out.txt\")\n"
        "#[cfg(test)]\nmod tests {\n    const FIXTURE: &str = include_str!(\"fixture.json\");\n}\n"
    ),
    "crates/client/cache-core/src/schema_change/unrecorded.schema": "marker\n",
    "crates/client/cache-core/src/engine/test/views.rs": 'const VIEW: &str = include_str!("project.graphql");\n',
    "crates/test-only/Cargo.toml": '[package]\nname = "test-only"\n',
    "crates/test-only/src/lib.rs": 'const X: &str = include_str!("not-built.txt");\n',
    "static_assets/schema.graphql": "type Query\n",
}


class NativeBuildInputs(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        for name, text in FILES.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        self.write_nix(LINUX_LIST)
        allowed = mock.patch.object(native_build_inputs, "NOT_IN_DESKTOP_BUILDS", {})
        allowed.start()
        self.addCleanup(allowed.stop)

    def write_nix(self, linux: str) -> None:
        nix = self.root / "nix/tauri-desktop.nix"
        nix.parent.mkdir(parents=True, exist_ok=True)
        nix.write_text(NIX.format(linux=linux))

    def run_check(self) -> tuple[int, str]:
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            code = native_build_inputs.main()
        return code, out.getvalue()

    def test_a_file_read_at_compile_time_but_missing_from_the_linux_sources_fails(self) -> None:
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("crates/client/cache-core/src/lib.rs:1: cache-core reads", out)
        self.assertIn("schema_change/unrecorded.schema", out)
        self.assertIn("Linux AppImage", out)
        # The macOS app takes all of crates/, so only the Linux build is named.
        self.assertNotIn("macOS app", out)

    def test_listing_the_file_passes(self) -> None:
        self.write_nix(LINUX_LIST + "          ../crates/client/cache-core/src/schema_change/unrecorded.schema\n")
        self.assertEqual(self.run_check(), (0, ""))

    def test_an_extension_filter_covers_the_file(self) -> None:
        self.write_nix(
            LINUX_LIST
            + '          (lib.fileset.fileFilter (file: file.hasExt "schema") ../crates/client/cache-core/src)\n'
        )
        self.assertEqual(self.run_check(), (0, ""))

    def test_a_file_outside_the_macos_sources_fails_for_macos(self) -> None:
        lib = self.root / "crates/client/cache-core/src/lib.rs"
        lib.write_text('const SCHEMA: &str = include_str!("../../../../static_assets/other.graphql");\n')
        (self.root / "static_assets/other.graphql").write_text("type Other\n")
        self.write_nix(LINUX_LIST + "          ../static_assets/other.graphql\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("static_assets/other.graphql", out)
        self.assertIn("macOS app", out)
        self.assertNotIn("Linux AppImage", out)

    def test_an_untracked_file_fails(self) -> None:
        self.write_nix(LINUX_LIST + "          ../crates/client/cache-core/src/schema_change/unrecorded.schema\n")
        (self.root / ".gitignore").write_text("*.schema\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("Git does not track it", out)

    def test_a_list_entry_the_check_cannot_read_fails(self) -> None:
        self.write_nix(LINUX_LIST + "          someFileset\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("`someFileset`", out)
        self.assertIn("not a form this check reads", out)

    def test_a_stale_allowlist_entry_fails(self) -> None:
        self.write_nix(LINUX_LIST + "          ../crates/client/cache-core/src/schema_change/unrecorded.schema\n")
        with mock.patch.object(native_build_inputs, "NOT_IN_DESKTOP_BUILDS", {"gone.js": "Android only"}):
            code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("`gone.js` is in NOT_IN_DESKTOP_BUILDS", out)


if __name__ == "__main__":
    unittest.main()
