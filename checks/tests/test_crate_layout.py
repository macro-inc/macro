"""Each rule fails on the mistake it guards against, in a throwaway tree."""
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import crate_layout  # noqa: E402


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


class CrateLayout(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        self.git("init", "-q")
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/*/*"]\n')

    def git(self, *args: str) -> None:
        subprocess.run(["git", *args], cwd=self.root, check=True)

    def layout(self) -> list[str]:
        return crate_layout.problems(self.root)

    def test_a_package_directly_under_crates_fails(self) -> None:
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/loose"]\n')
        package(self.root, "crates/loose", "loose")
        self.assertTrue(any(problem.startswith("crates/loose:") for problem in self.layout()))

    def test_a_package_nested_too_deep_fails(self) -> None:
        package(self.root, "crates/things/sub/widget/extra", "widget_extra")
        package(self.root, "crates/things/gadget", "gadget",
                '[dependencies]\nwidget_extra = { path = "../sub/widget/extra" }\n')
        self.assertTrue(any(problem.startswith("crates/things/sub/widget/extra:")
                            for problem in self.layout()))

    def test_a_crate_or_family_in_a_subgroup_passes(self) -> None:
        write(self.root, "Cargo.toml",
              '[workspace]\nmembers = ["crates/*/*", "crates/*/*/*", "crates/*/*/*/*"]\n')
        package(self.root, "crates/things/sub/widget", "widget")
        package(self.root, "crates/things/sub/gizmo/core", "gizmo_core")
        package(self.root, "crates/things/sub/gizmo/outbound", "gizmo_outbound")
        self.assertEqual(self.layout(), [])

    def test_a_layer_named_subgroup_fails(self) -> None:
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/things/core/widget"]\n')
        package(self.root, "crates/things/core/widget", "widget")
        self.assertTrue(any(problem.startswith("crates/things/core/widget:")
                            for problem in self.layout()))

    def test_a_subgroup_that_is_a_package_fails(self) -> None:
        write(self.root, "Cargo.toml",
              '[workspace]\nmembers = ["crates/things/widget", "crates/things/widget/extra"]\n')
        package(self.root, "crates/things/widget", "widget")
        package(self.root, "crates/things/widget/extra", "widget_extra")
        self.assertTrue(any(problem.startswith("crates/things/widget/extra:")
                            for problem in self.layout()))

    def test_excluded_nested_workspaces_do_not_affect_layout(self) -> None:
        write(self.root, "Cargo.toml", """\
            [workspace]
            members = ["crates/*/*"]
            exclude = ["crates/things/widget/fuzz", "crates/things/widget/container/sidecar"]
            """)
        package(self.root, "crates/things/widget", "widget")
        package(self.root, "crates/things/widget/fuzz", "widget_fuzz", "[workspace]")
        package(self.root, "crates/things/widget/container/sidecar", "widget_sidecar",
                "[workspace]")
        self.assertEqual(self.layout(), [])

    def test_a_package_that_is_neither_member_nor_excluded_fails(self) -> None:
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/things/widget"]\n')
        package(self.root, "crates/things/widget", "widget")
        package(self.root, "crates/things/orphan", "orphan")
        self.assertTrue(any(problem.startswith("crates/things/orphan:")
                            for problem in self.layout()))

    def test_an_unexcluded_nested_workspace_fails(self) -> None:
        package(self.root, "crates/things/widget", "widget")
        package(self.root, "crates/things/widget/fuzz", "widget_fuzz", "[workspace]")
        self.assertTrue(any(problem.startswith("crates/things/widget/fuzz:")
                            for problem in self.layout()))

    def test_an_unlisted_service_package_fails(self) -> None:
        package(self.root, "crates/things/widget", "widget")
        package(self.root, "services/orphan_service", "orphan_service")
        self.assertTrue(any(problem.startswith("services/orphan_service:")
                            for problem in self.layout()))

    def test_excluded_path_dependencies_do_not_become_members(self) -> None:
        write(self.root, "Cargo.toml", """\
            [workspace]
            members = ["crates/things/widget"]
            exclude = ["crates/things/widget/fuzz"]
            """)
        package(self.root, "crates/things/widget/fuzz", "widget_fuzz")
        package(self.root, "crates/things/widget", "widget",
                '[dev-dependencies]\nwidget_fuzz = { path = "fuzz" }\n')
        self.assertEqual(self.layout(), [])

    def test_dashes_in_tracked_cargo_directories_or_direct_children_fail(self) -> None:
        write(self.root, "tooling/extra-tools/scripts/check.py")
        package(self.root, "services/widget_service/load-test/worker", "widget_worker")
        package(self.root, "crates/clients/example-cache", "example-cache")
        self.git("add", "tooling", "services", "crates")
        self.assertEqual(crate_layout.dashed_directories(self.root), [
            "crates/clients/example-cache",
            "services/widget_service/load-test",
            "tooling/extra-tools",
        ])
        self.assertIn("tooling/extra-tools: use underscores in directory names", self.layout())

    def test_dashed_package_names_and_nested_data_paths_pass(self) -> None:
        package(self.root, "crates/local_cache/cache_wasm", "cache-wasm")
        write(self.root, "crates/local_cache/cache_wasm/fixtures/user-data/part-1.json")
        self.git("add", "crates")
        self.assertEqual(self.layout(), [])

    def test_cli_is_a_valid_layer_directory(self) -> None:
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/*/*/cli"]\n')
        package(self.root, "crates/things/widget/cli", "widget_cli")
        self.assertEqual(self.layout(), [])

    def test_a_crates_client_directory_fails(self) -> None:
        singular_client_group = Path("crates") / "client"
        (self.root / singular_client_group).mkdir(parents=True)
        self.assertTrue(any(problem.startswith(f"{singular_client_group}:") for problem in self.layout()))


if __name__ == "__main__":
    unittest.main()
