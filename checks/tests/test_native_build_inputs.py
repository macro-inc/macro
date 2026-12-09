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
    "apps/web/tauri/src-tauri/tauri.conf.json": "{}\n",
    "apps/web/tauri/src-tauri/icons/icon.png": "png\n",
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
        # Manifests are cached by relative path, and every test's tree uses the same paths.
        native_build_inputs.manifest.cache_clear()
        native_build_inputs.workspace_root.cache_clear()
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

    def listed(self) -> None:
        self.write_nix(LINUX_LIST + "          ../crates/client/cache-core/src/schema_change/unrecorded.schema\n")

    def test_a_read_after_a_test_only_item_is_still_checked(self) -> None:
        self.listed()
        lib = self.root / "crates/client/cache-core/src/lib.rs"
        lib.write_text(
            'const SCHEMA: &[u8] = include_bytes!("schema_change/unrecorded.schema");\n'
            "#[cfg(test)]\nfn helper() { let _ = include_str!(\"fixture.json\"); }\n"
            "#[cfg(test)]\nmod tests;\n"
            'const URL: &str = "https://example.com//path"; const LATE: &str = include_str!("late.txt");\n'
            '/* include_str!("old.txt") */\n'
        )
        (self.root / "crates/client/cache-core/src/late.txt").write_text("late\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("lib.rs:6: cache-core reads `crates/client/cache-core/src/late.txt`", out)
        self.assertNotIn("fixture.json", out)
        self.assertNotIn("old.txt", out)

    def test_a_crate_reached_through_workspace_inheritance_is_checked(self) -> None:
        self.listed()
        (self.root / "Cargo.toml").write_text(
            '[workspace]\nmembers = ["crates/*"]\n\n[workspace.dependencies]\nids = { path = "crates/ids" }\n'
        )
        manifest = self.root / "crates/client/cache-core/Cargo.toml"
        manifest.write_text('[package]\nname = "cache-core"\n\n[dependencies]\nids = { workspace = true }\n')
        (self.root / "crates/ids/src").mkdir(parents=True)
        (self.root / "crates/ids/Cargo.toml").write_text('[package]\nname = "ids"\n')
        (self.root / "crates/ids/src/lib.rs").write_text('const N: &str = include_str!("names.txt");\n')
        (self.root / "crates/ids/src/names.txt").write_text("a\n")
        for lock in ("apps/web/tauri/Cargo.lock", "apps/web/tauri/desktop-cef/Cargo.lock"):
            path = self.root / lock
            path.write_text(path.read_text() + '\n[[package]]\nname = "ids"\nversion = "0.1.0"\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("ids reads `crates/ids/src/names.txt`", out)

    def test_a_locked_crate_the_check_cannot_find_fails(self) -> None:
        self.listed()
        lock = self.root / "apps/web/tauri/Cargo.lock"
        lock.write_text(lock.read_text() + '\n[[package]]\nname = "hidden"\nversion = "0.1.0"\n')
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("path crate `hidden` is built but this check could not find", out)

    def test_a_build_script_input_named_through_a_variable_is_checked(self) -> None:
        self.listed()
        (self.root / "crates/client/cache-core/build.rs").write_text(
            'fn main() {\n    let path = "../../../static_assets/extra.graphql";\n'
            '    println!("cargo:rerun-if-changed={path}");\n    std::fs::read(path).unwrap();\n}\n'
        )
        (self.root / "static_assets/extra.graphql").write_text("type Extra\n")
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("build.rs:3: cache-core reads `static_assets/extra.graphql`", out)

    def test_binaries_and_test_directories_are_skipped(self) -> None:
        self.listed()
        (self.root / "crates/client/cache-core/src/bin").mkdir()
        (self.root / "crates/client/cache-core/src/bin/codegen.rs").write_text('const T: &str = include_str!("t.ts");\n')
        code, out = self.run_check()
        self.assertEqual((code, out), (0, ""))

    def test_a_listed_path_that_does_not_exist_fails(self) -> None:
        self.write_nix(
            LINUX_LIST
            + "          ../crates/client/cache-core/src/schema_change/unrecorded.schema\n"
            + "          ../crates/client/cache-core/src/schema_change/gone.schema\n"
        )
        code, out = self.run_check()
        self.assertEqual(code, 1)
        self.assertIn("`../crates/client/cache-core/src/schema_change/gone.schema` in `extraFileset`", out)
        self.assertIn("is not a tracked file or directory", out)

    def test_a_nested_crate_is_not_scanned_as_its_parent(self) -> None:
        self.listed()
        (self.root / "crates/client/cache-core/fuzz/src").mkdir(parents=True)
        (self.root / "crates/client/cache-core/fuzz/Cargo.toml").write_text('[package]\nname = "fuzz"\n')
        (self.root / "crates/client/cache-core/fuzz/src/main.rs").write_text('const C: &str = include_str!("c.txt");\n')
        self.assertEqual(self.run_check(), (0, ""))


if __name__ == "__main__":
    unittest.main()
