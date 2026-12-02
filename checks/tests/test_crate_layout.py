"""Each rule fails on the mistake it guards against, in a throwaway tree."""
import shutil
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
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/*/*"]\n')

    def layout(self) -> list[str]:
        return crate_layout.problems(self.root)

    def test_a_package_directly_under_crates_fails(self) -> None:
        write(self.root, "Cargo.toml", '[workspace]\nmembers = ["crates/loose"]\n')
        package(self.root, "crates/loose", "loose")
        self.assertTrue(any(problem.startswith("crates/loose:") for problem in self.layout()))

    def test_a_package_nested_too_deep_fails(self) -> None:
        package(self.root, "crates/things/widget/extra", "widget_extra")
        package(self.root, "crates/things/gadget", "gadget",
                '[dependencies]\nwidget_extra = { path = "../widget/extra" }\n')
        self.assertTrue(any(problem.startswith("crates/things/widget/extra:")
                            for problem in self.layout()))

    def test_nested_nonmembers_do_not_affect_layout(self) -> None:
        package(self.root, "crates/things/widget", "widget")
        package(self.root, "crates/things/widget/fuzz", "widget_fuzz", "[workspace]")
        package(self.root, "crates/things/widget/container/sidecar", "widget_sidecar")
        self.assertEqual(self.layout(), [])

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

    def test_a_crates_client_directory_fails(self) -> None:
        (self.root / "crates/client").mkdir(parents=True)
        self.assertTrue(any(problem.startswith("crates/client:") for problem in self.layout()))


if __name__ == "__main__":
    unittest.main()
