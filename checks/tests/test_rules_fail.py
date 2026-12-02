"""Each rule fails on the mistake it guards against, in a throwaway tree."""
import contextlib
import io
import os
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import crate_hex_split  # noqa: E402
import crate_layout  # noqa: E402
import service_dir_names  # noqa: E402


def write(root: Path, path: str, text: str = "") -> None:
    (root / path).parent.mkdir(parents=True, exist_ok=True)
    (root / path).write_text(textwrap.dedent(text))


def package(root: Path, path: str, name: str, dependencies: str = "",
            lib: str = "") -> None:
    write(root, f"{path}/Cargo.toml", f"""\
        [package]
        name = "{name}"
        version = "0.1.0"

        {dependencies}
        """)
    write(root, f"{path}/src/lib.rs", lib)


def split_family(root: Path) -> None:
    """crates/things/widget, split with a facade, and nothing wrong."""
    package(root, "crates/things/widget", "widget", lib="""\
        //! Widgets.
        #![deny(missing_docs)]
        pub use widget_core::*;
        #[cfg(feature = "inbound")]
        pub mod inbound {
            pub use widget_inbound::{router, State};
        }
        """)
    package(root, "crates/things/widget/core", "widget_core",
            '[dev-dependencies]\nsqlx = "0.8"\n')
    package(root, "crates/things/widget/inbound", "widget_inbound",
            '[dependencies]\nwidget_core = { path = "../core" }\n'
            '[dev-dependencies]\nwidget_outbound = { path = "../outbound" }\n')
    package(root, "crates/things/widget/outbound", "widget_outbound",
            '[dependencies]\nwidget_core = { path = "../core" }\nsqlx = "0.8"\n')


class Tree(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.root))
        write(self.root, "Cargo.toml", """\
            [workspace]
            members = ["crates/*/*", "crates/*/*/core", "crates/*/*/inbound",
                       "crates/*/*/outbound", "crates/workspace-hack"]
            """)
        package(self.root, "crates/workspace-hack", "workspace-hack")
        (self.root / "services/good_service").mkdir(parents=True)
        split_family(self.root)
        self.exclusions = mock.patch.object(crate_hex_split, "EXCLUSIONS", {})
        self.exclusions.start()
        self.addCleanup(self.exclusions.stop)

    def layout(self) -> list[str]:
        return crate_layout.problems(self.root)

    def hex(self) -> list[str]:
        return crate_hex_split.problems(self.root)

    def assertFlags(self, problems: list[str], fragment: str) -> None:
        self.assertTrue(any(fragment in p for p in problems),
                        f"no problem mentions {fragment!r}: {problems}")


class Passes(Tree):
    def test_a_clean_tree_passes_every_rule(self) -> None:
        self.assertEqual(self.layout(), [])
        self.assertEqual(self.hex(), [])
        with contextlib.chdir(self.root), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(service_dir_names.main(), 0)


class ServiceDirNames(Tree):
    def test_a_service_without_the_suffix_fails(self) -> None:
        (self.root / "services/foo").mkdir()
        out = io.StringIO()
        with contextlib.chdir(self.root), contextlib.redirect_stdout(out):
            self.assertEqual(service_dir_names.main(), 1)
        self.assertIn("services/foo", out.getvalue())


class CrateLayout(Tree):
    def test_a_package_directly_under_crates_fails(self) -> None:
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/loose"]\n')
        package(self.root, "crates/loose", "loose")
        self.assertFlags(self.layout(), "crates/loose")

    def test_a_package_nested_too_deep_fails(self) -> None:
        package(self.root, "crates/things/widget/extra", "widget_extra")
        package(self.root, "crates/things/gadget", "gadget",
                '[dependencies]\nwidget_extra = { path = "../widget/extra" }\n')
        self.assertFlags(self.layout(), "crates/things/widget/extra")

    def test_a_crates_client_directory_fails(self) -> None:
        (self.root / "crates/client").mkdir()
        self.assertFlags(self.layout(), "crates/client")


class HexSplit(Tree):
    def test_an_unsplit_crate_with_src_domain_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        write(self.root, "crates/things/gizmo/src/domain/mod.rs")
        problems = self.hex()
        self.assertFlags(problems, "crates/things/gizmo: library has src/domain")
        self.assertFlags(problems, "crates/things/gizmo: split into")

    def test_a_core_depending_on_sqlx_fails(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[dependencies]\nsqlx = "0.8"\n')
        self.assertFlags(self.hex(), "core depends on sqlx")

    def test_a_core_depending_on_an_aws_sdk_through_the_workspace_fails(self) -> None:
        with open(self.root / "Cargo.toml", "a") as manifest:
            manifest.write('[workspace.dependencies]\ns3 = { package = "aws-sdk-s3", version = "1" }\n')
        package(self.root, "crates/things/widget/core", "widget_core",
                '[target.\'cfg(unix)\'.dependencies]\ns3 = { workspace = true }\n')
        self.assertFlags(self.hex(), "core depends on aws-sdk-s3")

    def test_a_core_depending_on_its_own_outbound_even_in_tests_fails(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[dev-dependencies]\nwidget_outbound = { path = "../outbound" }\n')
        self.assertFlags(self.hex(), "core depends on its own outbound")

    def test_an_inbound_depending_on_an_outbound_fails(self) -> None:
        package(self.root, "crates/things/widget/inbound", "widget_inbound",
                '[dependencies]\nwidget_outbound = { path = "../outbound" }\n')
        self.assertFlags(self.hex(), "inbound depends on widget_outbound")

    def test_a_facade_with_code_fails(self) -> None:
        write(self.root, "crates/things/widget/src/lib.rs",
              "pub use widget_core::*;\npub fn helper() {}\n")
        self.assertFlags(self.hex(), "a facade only re-exports")

    def test_a_split_family_missing_a_side_fails_until_excluded(self) -> None:
        __import__("shutil").rmtree(self.root / "crates/things/widget/inbound")
        self.assertFlags(self.hex(), "has no inbound/")
        crate_hex_split.EXCLUSIONS["crates/things/widget"] = "no_inbound"
        self.assertEqual(self.hex(), [])

    def test_a_stale_exclusion_for_a_missing_crate_fails(self) -> None:
        crate_hex_split.EXCLUSIONS["crates/things/gone"] = "not_hexagonal"
        self.assertFlags(self.hex(), "crates/things/gone: excluded but no such")

    def test_a_stale_exclusion_for_a_split_crate_fails(self) -> None:
        crate_hex_split.EXCLUSIONS["crates/things/widget"] = "not_hexagonal"
        self.assertFlags(self.hex(), "excluded as not_hexagonal but already split")

    def test_a_not_hexagonal_crate_with_ports_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        write(self.root, "crates/things/gizmo/src/ports.rs")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "not_hexagonal"
        self.assertFlags(self.hex(), "excluded as not_hexagonal but has ports")

    def test_a_binary_crate_with_a_lib_target_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "binary"
        self.assertFlags(self.hex(), "excluded as binary but has a lib target")

    def test_an_unknown_reason_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "later"
        self.assertFlags(self.hex(), "unknown exclusion reason `later`")


if __name__ == "__main__":
    unittest.main()
