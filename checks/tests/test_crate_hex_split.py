"""Each rule fails on the mistake it guards against, in a throwaway tree."""
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import crate_hex_split  # noqa: E402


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
    """A widget family with two adapters."""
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
        self.addCleanup(shutil.rmtree, self.root)
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        write(self.root, "Cargo.toml", """\
            [workspace]
            members = ["crates/*/*", "crates/*/*/core", "crates/*/*/inbound",
                       "crates/*/*/outbound", "crates/*/*/cli", "crates/*/*/*/core",
                       "crates/*/*/*/inbound", "crates/*/*/*/outbound",
                       "crates/workspace_hack", "services/*"]
            """)
        package(self.root, "crates/workspace_hack", "workspace-hack")
        split_family(self.root)
        self.exclusions = mock.patch.object(crate_hex_split, "EXCLUSIONS", {})
        self.exclusions.start()
        self.addCleanup(self.exclusions.stop)
        allowlist = mock.patch.object(crate_hex_split, "COMPOSITION_ALLOWLIST", {})
        allowlist.start()
        self.addCleanup(allowlist.stop)

    def hex(self) -> list[str]:
        return crate_hex_split.problems(self.root)

    def assertFlags(self, problems: list[str], fragment: str) -> None:
        self.assertTrue(any(fragment in p for p in problems),
                        f"no problem mentions {fragment!r}: {problems}")


class HexSplit(Tree):
    def test_a_clean_split_passes(self) -> None:
        self.assertEqual(self.hex(), [])

    def test_an_unsplit_crate_with_src_domain_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        write(self.root, "crates/things/gizmo/src/domain/mod.rs")
        problems = self.hex()
        self.assertFlags(problems, "crates/things/gizmo: library has src/domain")
        self.assertFlags(problems, "crates/things/gizmo: split into")

    def test_a_core_depending_on_sqlx_fails(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[dependencies]\nsqlx = { version = "0.8", optional = true }\n')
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

    def test_a_core_depending_on_another_inbound_in_tests_fails(self) -> None:
        with open(self.root / "Cargo.toml", "a") as manifest:
            manifest.write("""\
[workspace.dependencies]
aliased_inbound = { package = "other_inbound", version = "1" }
""")
        package(self.root, "crates/things/widget/core", "widget_core", """\
            [target.'cfg(unix)'.dev-dependencies]
            aliased_inbound = { workspace = true }
            """)
        self.assertFlags(self.hex(), "core depends on adapter other_inbound (dev-dependencies)")

    def test_a_core_depending_on_another_outbound_in_tests_fails(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core", """\
            [dev-dependencies]
            aliased_outbound = { package = "other_outbound", version = "1" }
            """)
        self.assertFlags(self.hex(), "core depends on adapter other_outbound (dev-dependencies)")

    def test_an_inbound_depending_on_an_outbound_fails(self) -> None:
        package(self.root, "crates/things/widget/inbound", "widget_inbound",
                '[dependencies]\nwidget_outbound = { path = "../outbound" }\n')
        self.assertFlags(self.hex(), "inbound depends on widget_outbound")

    def test_a_family_in_a_subgroup_is_checked_like_any_family(self) -> None:
        package(self.root, "crates/things/sub/gizmo/core", "gizmo_core",
                '[dependencies]\nsqlx = "0.8"\n')
        package(self.root, "crates/things/sub/gizmo/inbound", "gizmo_inbound",
                '[dependencies]\ngizmo_core = { path = "../core" }\n')
        package(self.root, "crates/things/sub/gizmo/outbound", "gizmo_outbound",
                '[dependencies]\ngizmo_core = { path = "../core" }\n')
        self.assertFlags(self.hex(), "crates/things/sub/gizmo/core")

    def test_an_inbound_depending_on_another_familys_outbound_in_tests_fails(self) -> None:
        with open(self.root / "Cargo.toml", "a") as manifest:
            manifest.write("""\
[workspace.dependencies]
other_adapter = { package = "other_outbound", version = "1" }
""")
        package(self.root, "crates/things/widget/inbound", "widget_inbound",
                '[target.\'cfg(unix)\'.dev-dependencies]\nother_adapter = { workspace = true }\n')
        self.assertFlags(self.hex(), "inbound depends on other_outbound (dev-dependencies)")

    def test_a_family_root_manifest_fails_even_if_not_a_package(self) -> None:
        write(self.root, "crates/things/widget/Cargo.toml", "[workspace]")
        self.assertFlags(self.hex(), "widget/Cargo.toml: remove it")

    def test_a_family_root_source_directory_fails(self) -> None:
        write(self.root, "crates/things/widget/src/notes.txt")
        self.assertFlags(self.hex(), "widget/src: remove it")

    def test_a_dependency_on_a_removed_facade_fails(self) -> None:
        package(self.root, "services/gizmo_service", "gizmo_service",
                '[dependencies]\nlegacy = { package = "widget", version = "1" }\n')
        self.assertFlags(self.hex(), "depends on removed facade widget")

    def test_operational_binaries_go_in_cli(self) -> None:
        source = "crates/things/widget/outbound/src/bin/backfill.rs"
        write(self.root, source, "fn main() {}")
        self.assertFlags(self.hex(), "move operational binary backfill to crates/things/widget/cli")
        write(self.root, "crates/things/widget/cli/Cargo.toml",
              '[package]\nname = "widget_cli"\nversion = "0.1.0"\n')
        (self.root / source).unlink()
        write(self.root, "crates/things/widget/cli/src/bin/backfill.rs", "fn main() {}")
        self.assertEqual(self.hex(), [])

    def test_schema_exporters_stay_in_their_layer(self) -> None:
        write(self.root, "crates/things/widget/core/src/bin/export_types.rs", "fn main() {}")
        write(self.root, "crates/things/widget/inbound/src/bin/widget_openapi.rs", "fn main() {}")
        self.assertEqual(self.hex(), [])

    def test_normal_cli_dependency_fails_even_from_its_own_family(self) -> None:
        package(self.root, "crates/things/widget/outbound", "widget_outbound",
                '[dependencies]\nwidget_cli = "1"\n')
        self.assertFlags(self.hex(), "cli is only for its own tests")

    def test_a_library_may_not_depend_on_all_three_layers(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo",
                '[dependencies]\nwidget_core = "1"\nwidget_inbound = "1"\nwidget_outbound = "1"\n')
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "not_hexagonal"
        self.assertFlags(self.hex(), "depends on all three widget layers")
        package(self.root, "crates/things/gizmo", "gizmo",
                '[dev-dependencies]\nwidget_core = "1"\nwidget_inbound = "1"\nwidget_outbound = "1"\n')
        self.assertEqual(self.hex(), [])

    def test_an_outbound_depending_on_an_inbound_fails(self) -> None:
        package(self.root, "crates/things/widget/outbound", "widget_outbound",
                '[dependencies]\nwidget_inbound = "1"\n')
        self.assertFlags(self.hex(), "outbound depends on widget_inbound")

    def test_an_outbound_depending_on_its_own_inbound_in_tests_passes(self) -> None:
        package(self.root, "crates/things/widget/outbound", "widget_outbound",
                '[dev-dependencies]\nwidget_inbound = { path = "../inbound" }\n')
        self.assertEqual(self.hex(), [])

    def test_an_outbound_depending_on_another_inbound_in_tests_fails(self) -> None:
        with open(self.root / "Cargo.toml", "a") as manifest:
            manifest.write("""\
[workspace.dependencies]
other_adapter = { package = "other_inbound", version = "1" }
""")
        package(self.root, "crates/things/widget/outbound", "widget_outbound",
                '[target.\'cfg(unix)\'.dev-dependencies]\nother_adapter = { workspace = true }\n')
        self.assertFlags(self.hex(), "outbound depends on other_inbound (dev-dependencies)")

    def test_composition_allowance_must_match_a_real_composition(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo",
                '[dependencies]\nwidget_core = "1"\nwidget_inbound = "1"\nwidget_outbound = "1"\n')
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "not_hexagonal"
        crate_hex_split.COMPOSITION_ALLOWLIST["crates/things/gizmo"] = "composition"
        self.assertEqual(self.hex(), [])
        (self.root / "crates/things/gizmo/Cargo.toml").write_text(
            '[package]\nname = "gizmo"\nversion = "0.1.0"\n'
            '[dependencies]\nwidget_core = "1"\nwidget_inbound = "1"\n')
        self.assertFlags(self.hex(), "stale composition allowance")
        crate_hex_split.COMPOSITION_ALLOWLIST.clear()
        self.assertEqual(self.hex(), [])

    def test_banned_feature_forwarding_is_reported_even_on_a_service(self) -> None:
        package(self.root, "services/gizmo_service", "gizmo_service",
                '[dependencies]\naliased = { package = "widget_core", version = "1" }\n'
                '[features]\nstale = ["aliased/inbound"]\n')
        self.assertFlags(self.hex(), "remove request for layer feature widget_core/inbound")

    def test_layer_features_and_core_axum_fail(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\ninbound = []\naxum = []\n')
        self.assertFlags(self.hex(), "remove layer feature inbound")
        self.assertFlags(self.hex(), "remove layer feature axum")

    def test_unused_or_ineffective_features_fail(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\nunused = []\nempty = []\ndefault = ["empty"]\n',
                '#[cfg(feature = "unused")]\npub const UNUSED: bool = true;\n'
                '// #[cfg(feature = "empty")]\n'
                '/* /* Nested comment */ #[cfg(feature = "empty")] */\n'
                'const DOCUMENTATION: &str = r#"#[cfg(feature = "empty")]"#;\n')
        self.assertFlags(self.hex(), "feature unused is never enabled")
        self.assertFlags(self.hex(), "feature empty switches no optional behaviour")

    def test_dependency_forwarding_enables_a_real_feature(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\nschema = ["dep:utoipa"]\n'
                '[dependencies]\nutoipa = { version = "5", optional = true }\n')
        package(self.root, "services/gizmo_service", "gizmo_service",
                '[features]\ndefault = ["aliased/schema"]\n'
                '[dependencies]\naliased = { package = "widget_core", version = "1" }\n')
        self.assertEqual(self.hex(), [])

    def test_tracked_cargo_feature_request_enables_a_real_feature(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\nschema = []\nunused = []\nempty = []\n',
                '#[cfg(feature = "schema")]\npub const SCHEMA: bool = true;\n'
                '#[cfg(feature = "unused")]\npub const UNUSED: bool = true;\n')
        write(self.root, "crates/things/widget/AGENTS.md",
              'Run `cargo test -p widget_core --features=schema,empty`.\n'
              'Run `cargo test -p widget_core -- --features unused`.\n')
        write(self.root, "crates/things/widget/README.md",
              'Run `cargo test -p widget_core --features unused`.\n')
        subprocess.run(["git", "add", "crates/things/widget/AGENTS.md"],
                       cwd=self.root, check=True)
        problems = self.hex()
        self.assertFalse(any("feature schema" in issue for issue in problems), problems)
        self.assertFlags(problems, "feature unused is never enabled")
        self.assertFlags(problems, "feature empty switches no optional behaviour")

    def test_just_recipe_feature_request_enables_a_real_feature(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\nschema = []\nunused = []\n',
                '#[cfg(feature = "schema")]\npub const SCHEMA: bool = true;\n'
                '#[cfg(feature = "unused")]\npub const UNUSED: bool = true;\n')
        write(self.root, "crates/things/widget/AGENTS.md",
              'Run `just rust-test -p widget_core --features schema`.\n')
        subprocess.run(["git", "add", "crates/things/widget/AGENTS.md"],
                       cwd=self.root, check=True)
        problems = self.hex()
        self.assertFalse(any("feature schema" in issue for issue in problems), problems)
        self.assertFlags(problems, "feature unused is never enabled")

    def test_package_local_recipe_enables_a_forwarded_feature(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\nschema = []\n',
                '#[cfg(feature = "schema")]\npub const SCHEMA: bool = true;\n')
        package(self.root, "services/gizmo_service", "gizmo_service",
                '[features]\nlocal = ["aliased/schema"]\n'
                '[dependencies]\naliased = { package = "widget_core", version = "1" }\n')
        write(self.root, "services/gizmo_service/justfile",
              'local:\n    cargo run -F local\n')
        subprocess.run(["git", "add", "services/gizmo_service/justfile"],
                       cwd=self.root, check=True)
        self.assertEqual(self.hex(), [])

    def test_a_split_family_missing_a_side_fails_until_excluded(self) -> None:
        shutil.rmtree(self.root / "crates/things/widget/inbound")
        self.assertFlags(self.hex(), "has no inbound/")
        crate_hex_split.EXCLUSIONS["crates/things/widget"] = "no_inbound"
        self.assertEqual(self.hex(), [])

    def test_a_stale_exclusion_for_a_missing_crate_fails(self) -> None:
        crate_hex_split.EXCLUSIONS["crates/things/gone"] = "not_hexagonal"
        self.assertFlags(self.hex(), "crates/things/gone: excluded but no such")

    def test_a_stale_exclusion_for_a_split_crate_fails(self) -> None:
        crate_hex_split.EXCLUSIONS["crates/things/widget"] = "not_hexagonal"
        self.assertFlags(self.hex(), "excluded as not_hexagonal but already split")

    def test_a_missing_side_exclusion_requires_a_split(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "no_inbound"
        self.assertFlags(self.hex(), "excluded as no_inbound but has no core/")

    def test_a_not_hexagonal_crate_with_ports_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        write(self.root, "crates/things/gizmo/src/ports.rs")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "not_hexagonal"
        self.assertFlags(self.hex(), "excluded as not_hexagonal but has ports")

    def test_an_unsplit_crate_with_inline_ports_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo", lib="pub mod ports {}")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "not_hexagonal"
        self.assertFlags(self.hex(), "excluded as not_hexagonal but has ports")

    def test_inactive_optional_dependency_does_not_enable_features(self) -> None:
        package(self.root, "crates/things/widget/core", "widget_core",
                '[features]\nschema = ["dep:utoipa"]\n'
                '[dependencies]\nutoipa = { version = "5", optional = true }\n')
        package(self.root, "services/gizmo_service", "gizmo_service",
                '[features]\ndefault = ["aliased?/schema"]\n'
                '[dependencies]\naliased = { package = "widget_core", version = "1", '
                'optional = true, features = ["schema"] }\n')
        self.assertFlags(self.hex(), "feature schema is never enabled")

    def test_a_binary_crate_with_a_lib_target_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        write(self.root, "crates/things/gizmo/src/main.rs", "fn main() {}")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "binary"
        self.assertFlags(self.hex(), "excluded as binary but has a lib target")

    def test_a_binary_exclusion_requires_a_bin_target(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        (self.root / "crates/things/gizmo/src/lib.rs").unlink()
        write(self.root, "crates/things/gizmo/examples/gizmo.rs", "fn main() {}")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "binary"
        self.assertFlags(self.hex(), "excluded as binary but has no bin target")
        write(self.root, "crates/things/gizmo/src/bin/gizmo.rs", "fn main() {}")
        self.assertEqual(self.hex(), [])

    def test_an_unknown_reason_fails(self) -> None:
        package(self.root, "crates/things/gizmo", "gizmo")
        crate_hex_split.EXCLUSIONS["crates/things/gizmo"] = "later"
        self.assertFlags(self.hex(), "unknown exclusion reason `later`")


if __name__ == "__main__":
    unittest.main()


class RustFeatures(unittest.TestCase):
    def test_a_string_continued_across_lines_hides_no_later_cfg(self) -> None:
        source = (
            'let text = "first line \\\n second line";\n'
            '#[cfg(feature = "test-suite")]\n'
            'pub mod suite;\n'
        )
        self.assertEqual(crate_hex_split.rust_features(source), {"test-suite"})
