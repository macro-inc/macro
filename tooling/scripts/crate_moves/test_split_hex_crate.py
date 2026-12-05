"""Regression coverage for split feature activation and replay patches."""
import contextlib
import io
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import split_hex_crate as split
import replay_hex_split as replay


class Features(unittest.TestCase):
    def manifests(self, features, source):
        output = {}
        manifest = {
            "package": {"name": "demo", "version": "0.1.0", "edition": "2024"},
            "dependencies": {"d": {"version": "1", "optional": True}},
            "features": features,
        }
        with patch.object(split, "read", return_value=source), patch.object(
            split, "write", side_effect=lambda p, t: output.__setitem__(p, tomllib.loads(t))
        ):
            split.write_manifests(
                "crates/test/demo", "demo", manifest, ["core", "outbound"],
                {"core": "demo_core", "outbound": "demo_outbound"},
                {"core": [], "outbound": []}, {"core": ["core.rs"], "outbound": []},
                [], {}, features,
            )
        return output["crates/test/demo/core/Cargo.toml"], output["crates/test/demo/Cargo.toml"]

    def test_strong_and_weak_dependency_feature_activation(self):
        core, _ = self.manifests(
            {"strong": ["d/serde"], "weak": ["d?/serde"]},
            '#[cfg(feature="strong")] fn f(){d::f();}',
        )
        self.assertIn("d/serde", core["features"]["strong"])
        self.assertIn("d?/serde", core["features"]["weak"])
        self.assertEqual(split.activated_deps(core["features"], {"strong"}), {"d"})
        self.assertEqual(split.activated_deps(core["features"], {"weak"}), set())

    def test_default_dependency_activation_is_forwarded(self):
        for entry in ("dep:d", "d/serde"):
            with self.subTest(entry=entry):
                core, facade = self.manifests({"default": [entry]}, "fn f(){d::f();}")
                self.assertEqual(core["features"]["default"], [entry])
                self.assertEqual(facade["features"]["default"], ["demo_core/default"])
                self.assertNotIn("d", facade["dependencies"])

    def test_no_default_facade_does_not_enable_layer_defaults(self):
        core, facade = self.manifests(
            {"default": ["extra"], "extra": ["dep:d"]},
            '#[cfg(feature="extra")] fn f(){d::f();}',
        )
        self.assertEqual(core["features"]["default"], ["extra"])
        self.assertIn("demo_core/default", facade["features"]["default"])
        for spec in facade["dependencies"].values():
            self.assertFalse(spec["default-features"])

    def test_standalone_layer_keeps_intermediate_feature_chain(self):
        core, _ = self.manifests(
            {"full": ["middle"], "middle": ["leaf"], "leaf": ["dep:d"]},
            '#[cfg(feature="full")] fn f(){d::f();}',
        )
        active = split.feature_closure(core["features"], ["full"])
        self.assertEqual(active, {"full", "middle", "leaf"})
        self.assertEqual(split.activated_deps(core["features"], active), {"d"})

    def test_gate_requirements_are_available_in_standalone_adapter(self):
        for features, gates in (
            ({"outbound": ["d/serde"]}, ["outbound"]),
            ({"outbound": ["alias"], "alias": ["d/serde"]}, ["outbound"]),
            ({"one": ["dep:d", "d/serde"], "two": ["d/serde"]}, ["one", "two"]),
        ):
            with self.subTest(features=features):
                output = {}
                manifest = {
                    "package": {"name": "demo", "version": "0.1.0"},
                    "dependencies": {"d": {"version": "1", "optional": True}},
                    "features": features,
                }
                with patch.object(split, "read", return_value="fn f(){d::needs_serde();}"), patch.object(
                    split, "write", side_effect=lambda p, t: output.__setitem__(p, tomllib.loads(t))
                ):
                    split.write_manifests(
                        "crates/test/demo", "demo", manifest, ["core", "outbound"],
                        {"core": "demo_core", "outbound": "demo_outbound"},
                        {"core": [], "outbound": gates},
                        {"core": [], "outbound": ["outbound.rs"]}, [], {}, features,
                    )
                adapter = output["crates/test/demo/outbound/Cargo.toml"]
                dependency = adapter["dependencies"]["d"]
                self.assertNotIn("optional", dependency)
                self.assertIn("serde", dependency["features"])
                self.assertFalse(adapter["dependencies"]["demo_core"]["default-features"])

    def test_target_dependency_gate_tracks_transformed_optionality(self):
        output = {}
        manifest = {
            "package": {"name": "demo", "version": "0.1.0"},
            "target": {"cfg(unix)": {"dependencies": {"d": {"version": "1", "optional": True}}}},
            "features": {"outbound": ["dep:d"]},
        }
        with patch.object(split, "read", return_value="fn f(){d::f();}"), patch.object(
            split, "write", side_effect=lambda p, t: output.__setitem__(p, tomllib.loads(t))
        ):
            split.write_manifests(
                "crates/test/demo", "demo", manifest, ["core", "outbound"],
                {"core": "demo_core", "outbound": "demo_outbound"},
                {"core": [], "outbound": ["outbound"]},
                {"core": [], "outbound": ["outbound.rs"]}, [], {}, manifest["features"],
            )
        adapter = output["crates/test/demo/outbound/Cargo.toml"]
        self.assertNotIn("optional", adapter["target"]["cfg(unix)"]["dependencies"]["d"])
        self.assertNotIn("dep:d", adapter.get("features", {}).get("outbound", []))


class Snapshots(unittest.TestCase):
    def test_snapshots_follow_their_module_into_its_layer_crate(self):
        cases = [
            ("demo__domain__fold__test__pinned.snap", "core", "demo_core__fold__test__pinned.snap"),
            ("demo__replay__test__case@first_run.sse.snap", "core", "demo_core__replay__test__case@first_run.sse.snap"),
            ("demo__inbound__acp__test__init.snap", "inbound", "demo_inbound__acp__test__init.snap"),
            ("demo__outbound__pg__test__row.snap", "outbound", "demo_outbound__pg__test__row.snap"),
        ]
        for name, part, renamed in cases:
            self.assertEqual(
                split.layer_snapshot_name(name, "demo", f"demo_{part}", split.LAYER_OF[part]), renamed
            )

    def test_other_files_and_crates_keep_their_names(self):
        for name in ("demo__domain__x.snap.new", "other__domain__x.snap", "README.md", "demo_core__x.snap"):
            self.assertIsNone(split.layer_snapshot_name(name, "demo", "demo_core", "domain"))


class Fixup(unittest.TestCase):
    def test_new_fixup_files_replay_without_changing_index(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            family = "crates/test/demo"
            source = root / family / "lib.rs"
            source.parent.mkdir(parents=True)
            source.write_text("// original\n")

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root)

            git("init", "-q")
            git("add", ".")
            source.write_text("// generated\n")
            git("add", ".")
            original_index = (root / ".git/index").read_bytes()
            source.write_text("// generated\nmod extra;\n")
            extra = source.parent / "extra.rs"
            extra.write_text("pub fn extra() {}\n")
            (root / "unrelated.txt").write_text("leave alone\n")
            patch_path = root / "fixup.patch"
            with patch.object(split, "ROOT", str(root)), patch.object(split, "SPLITS", str(root)), contextlib.redirect_stdout(io.StringIO()):
                split.save_fixup(family, "demo", str(patch_path))
            self.assertEqual((root / ".git/index").read_bytes(), original_index)
            self.assertNotIn("unrelated.txt", patch_path.read_text())
            self.assertIn("new file mode", patch_path.read_text())
            source.write_text("// generated\n")
            extra.unlink()
            git("apply", str(patch_path))
            self.assertEqual(source.read_text(), "// generated\nmod extra;\n")
            self.assertEqual(extra.read_text(), "pub fn extra() {}\n")

    def test_snapshot_renames_stay_small_and_preserve_index(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            family = "crates/test/demo"
            source = root / family / "old.snap"
            source.parent.mkdir(parents=True)
            source.write_text("snapshot contents\n")
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            subprocess.run(["git", "add", "."], cwd=root, check=True)
            original_index = (root / ".git/index").read_bytes()
            source.rename(source.with_name("new.snap"))
            patch_path = root / "fixup.patch"
            with patch.object(split, "ROOT", str(root)), patch.object(split, "SPLITS", str(root)), contextlib.redirect_stdout(io.StringIO()):
                split.save_fixup(family, "demo", str(patch_path))
            self.assertIn("rename from", patch_path.read_text())
            self.assertIn("rename to", patch_path.read_text())
            self.assertNotIn("+snapshot contents", patch_path.read_text())
            self.assertEqual((root / ".git/index").read_bytes(), original_index)

    def test_only_new_files_do_not_delete_existing_patch(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            family = "crates/test/demo"
            source = root / family / "extra.rs"
            source.parent.mkdir(parents=True)
            source.write_text("pub fn extra() {}\n")
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            patch_path = root / "fixup.patch"
            patch_path.write_text("old patch")
            with patch.object(split, "ROOT", str(root)), patch.object(split, "SPLITS", str(root)), contextlib.redirect_stdout(io.StringIO()):
                split.save_fixup(family, "demo", str(patch_path))
            self.assertIn("new file mode", patch_path.read_text())
            self.assertNotEqual(patch_path.read_text(), "old patch")


class MissingAdapters(unittest.TestCase):
    @staticmethod
    def fixture_files(gated):
        gate = '#[cfg(feature = "api")]\n' if gated else ''
        features = '[features]\ndefault = ["api"]\napi = ["dep:d", "d/required"]\nweak = ["d?/required"]\n' if gated else ''
        dependency = 'd = { workspace = true, optional = true }' if gated else 'd = { workspace = true, features = ["required"] }'
        required = 'required-features = ["api"]\n' if gated else ''
        return {
            'Cargo.toml': '[workspace]\nresolver = "3"\nmembers = [\n "crates/fixture/demo",\n "crates/fixture/d",\n "caller",\n]\n[workspace.dependencies]\ndemo = { path = "crates/fixture/demo" }\nd = { path = "crates/fixture/d" }\n',
            'crates/fixture/demo/Cargo.toml': '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2024"\n[lib]\npath = "src/lib.rs"\n[[bin]]\nname = "demo_openapi"\npath = "src/openapi.rs"\n' + required + features + '[dependencies]\n' + dependency + '\n',
            'crates/fixture/demo/src/lib.rs': gate + 'pub mod api;\n' + gate + 'mod dto;\nmod domain;\nmod outbound;\n' + gate + 'pub use api::ApiDoc;\npub use domain::Record;\npub use outbound::value as persisted_value;\n',
            'crates/fixture/demo/src/domain.rs': 'pub struct Record { pub value: u8 }\n',
            'crates/fixture/demo/src/outbound.rs': 'pub fn value(record: crate::domain::Record) -> u8 { record.value }\n',
            'crates/fixture/demo/src/api.rs': 'pub struct ApiDoc;\npub fn route(record: crate::domain::Record) -> u8 { crate::dto::status() + record.value }\nimpl ApiDoc { pub fn example() -> &' + "'static str" + ' { include_str!("../example.md") } }\n',
            'crates/fixture/demo/src/dto.rs': 'pub fn status() -> u8 { d::required() }\n',
            'crates/fixture/demo/src/openapi.rs': 'fn main() { assert_eq!(demo::api::route(demo::Record { value: 1 }), 8); assert_eq!(demo::ApiDoc::example(), "recorded example\\n"); }\n',
            'crates/fixture/demo/example.md': 'recorded example\n',
            'crates/fixture/d/Cargo.toml': '[package]\nname = "d"\nversion = "0.1.0"\nedition = "2024"\n[features]\nrequired = []\n',
            'crates/fixture/d/src/lib.rs': '#[cfg(feature = "required")] pub fn required() -> u8 { 7 }\n',
            'caller/Cargo.toml': '[package]\nname = "caller"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\ndemo = { workspace = true }\n',
            'caller/src/lib.rs': 'pub fn call() -> u8 { demo::api::route(demo::Record { value: 1 }) }\n#[test] fn public_api_is_unchanged() { assert_eq!(call(), 8); assert_eq!(demo::persisted_value(demo::Record { value: 2 }), 2); assert_eq!(demo::ApiDoc::example(), "recorded example\\n"); }\n',
            'tooling/scripts/crate_moves/hex_splits/demo.toml': '[place]\napi = "inbound"\n',
        }

    def test_explicit_module_placement_creates_missing_adapter(self):
        for gated, placed in ((gated, placed) for gated in (False, True) for placed in (False, True)):
            with self.subTest(gated=gated, placed=placed), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                files = self.fixture_files(gated)
                if not placed:
                    del files['tooling/scripts/crate_moves/hex_splits/demo.toml']
                for path, text in files.items():
                    target = root / path
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_text(text)
                subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
                subprocess.run(['git', 'add', '.'], cwd=root, check=True)
                subprocess.run(['git', '-c', 'user.name=Agent', '-c', 'user.email=agent@example.com', 'commit', '-qm', 'fixture'], cwd=root, check=True)
                original_run = split.run
                def run(*args, **kwargs):
                    if args[0] == 'rustfmt':
                        return None
                    return original_run(*args, **kwargs)
                import os
                previous = os.getcwd()
                try:
                    os.chdir(root)
                    with patch.object(split, 'ROOT', str(root)), patch.object(split, 'run', side_effect=run), patch.object(
                        split, 'SPLITS', str(root / 'tooling/scripts/crate_moves/hex_splits')
                    ), patch.object(sys, 'argv', ['split_hex_crate.py', '--no-fixup', 'crates/fixture/demo']), contextlib.redirect_stdout(io.StringIO()):
                        split.main()
                finally:
                    os.chdir(previous)
                family = root / 'crates/fixture/demo'
                if not placed:
                    self.assertFalse((family / 'inbound').exists())
                    self.assertTrue((family / 'src/api.rs').is_file())
                    self.assertIn('pub mod api;', (family / 'src/lib.rs').read_text())
                    continue
                self.assertTrue((family / 'inbound/src/api.rs').is_file())
                self.assertTrue((family / 'inbound/src/dto.rs').is_file())
                self.assertEqual((family / 'example.md').read_text(), 'recorded example\n')
                self.assertIn('include_str!("../../example.md")', (family / 'inbound/src/api.rs').read_text())
                self.assertIn('pub use demo_inbound::api;', (family / 'src/lib.rs').read_text())
                self.assertIn('pub use api::ApiDoc;', (family / 'src/lib.rs').read_text())
                self.assertIn('demo_core::Record', (family / 'inbound/src/api.rs').read_text())
                inbound = tomllib.loads((family / 'inbound/Cargo.toml').read_text())
                self.assertFalse(inbound['dependencies']['demo_core']['default-features'])
                facade = tomllib.loads((family / 'Cargo.toml').read_text())
                self.assertFalse(facade['dependencies']['demo_inbound']['default-features'])
                self.assertEqual(facade['bin'][0]['path'], 'src/openapi.rs')
                if gated:
                    self.assertIn('demo_inbound/api', facade['features']['api'])
                    self.assertIn('d/required', inbound['features']['api'])
                    self.assertIn('d?/required', inbound['features']['weak'])


class LayerRootPaths(unittest.TestCase):
    def test_layer_root_file_keeps_its_relative_resource_paths(self):
        files = {
            'Cargo.toml': '[workspace]\nresolver = "3"\nmembers = [\n "crates/fixture/demo",\n]\n[workspace.dependencies]\ndemo = { path = "crates/fixture/demo" }\n',
            'crates/fixture/demo/Cargo.toml': '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2024"\n',
            'crates/fixture/demo/src/lib.rs': 'pub mod domain;\npub mod outbound;\n',
            'crates/fixture/demo/src/domain.rs': 'pub mod search;\npub const PROMPT: &str = include_str!("../prompts/a.txt");\n',
            'crates/fixture/demo/src/domain/search.rs': 'pub const QUERY: &str = include_str!("../../prompts/b.txt");\n',
            'crates/fixture/demo/src/outbound.rs': 'pub mod client;\npub const PROMPT: &str = include_str!("../prompts/a.txt");\n',
            'crates/fixture/demo/src/outbound/client.rs': 'pub fn client() -> &\'static str { crate::domain::PROMPT }\n',
            'crates/fixture/demo/prompts/a.txt': 'a\n',
            'crates/fixture/demo/prompts/b.txt': 'b\n',
            'tooling/scripts/crate_moves/hex_splits/demo.toml': '[place]\nprompts = "core"\n',
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for path, text in files.items():
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(text)
            subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
            subprocess.run(['git', 'add', '.'], cwd=root, check=True)
            subprocess.run(['git', '-c', 'user.name=Agent', '-c', 'user.email=agent@example.com', 'commit', '-qm', 'fixture'], cwd=root, check=True)
            original_run = split.run
            def run(*args, **kwargs):
                if args[0] == 'rustfmt':
                    return None
                return original_run(*args, **kwargs)
            import os
            previous = os.getcwd()
            try:
                os.chdir(root)
                with patch.object(split, 'ROOT', str(root)), patch.object(split, 'run', side_effect=run), patch.object(
                    split, 'SPLITS', str(root / 'tooling/scripts/crate_moves/hex_splits')
                ), patch.object(sys, 'argv', ['split_hex_crate.py', '--no-fixup', 'crates/fixture/demo']), contextlib.redirect_stdout(io.StringIO()):
                    split.main()
            finally:
                os.chdir(previous)
            family = root / 'crates/fixture/demo'
            self.assertTrue((family / 'core/prompts/a.txt').is_file())
            self.assertIn('include_str!("../prompts/a.txt")', (family / 'core/src/lib.rs').read_text())
            self.assertIn('include_str!("../prompts/b.txt")', (family / 'core/src/search.rs').read_text())
            self.assertIn('include_str!("../../core/prompts/a.txt")', (family / 'outbound/src/lib.rs').read_text())
            self.assertFalse((family / 'src/domain').exists())


class Normalize(unittest.TestCase):
    def test_existing_adapters_move_inward_and_keep_direct_caller_defaults(self):
        for defaults, adapter_defaults in ((a, b) for a in (False, True) for b in (False, True, None)):
            with self.subTest(defaults=defaults, adapter_defaults=adapter_defaults), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                family = "crates/test/demo"
                files = {
                    "Cargo.toml": '[workspace]\nresolver = "3"\nmembers = [\n  "caller",\n]\n[workspace.dependencies]\ndemo = { path = "crates/test/demo", default-features = false }\ndemo_inbound = { path = "crates/test/demo_inbound" }\n',
                    family + "/Cargo.toml": '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2024"\n[features]\ndefault = ["extra"]\nextra = []\n',
                    family + "/src/lib.rs": 'pub mod domain;\npub use domain::Value;\n',
                    family + "/src/domain.rs": 'pub struct Value;\n#[cfg(feature="extra")] pub fn extra() {}\n',
                    family + "_inbound/Cargo.toml": '[package]\nname = "demo_inbound"\nversion = "0.1.0"\nedition = "2024"\n[features]\ndefault = ["extra"]\nextra = []\n[dependencies]\ndemo = { workspace = true }\n',
                    family + "_inbound/src/lib.rs": 'use demo::domain::Value;\npub fn route(_: Value) {}\n',
                    "caller/src/lib.rs": "pub fn caller() {}\n",
                    "caller/Cargo.toml": '[package]\nname = "caller"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\ndemo_inbound = { workspace = true }\n',
                }
                adapter_entry = 'demo_inbound = { path = "crates/test/demo_inbound" }'
                if adapter_defaults is None:
                    files["Cargo.toml"] = files["Cargo.toml"].replace(adapter_entry + "\n", "")
                    files["Cargo.toml"] = files["Cargo.toml"].replace('  "caller",', '  "caller",\n  "crates/test/demo_inbound",')
                    files["caller/Cargo.toml"] = '[package]\nname="caller"\nversion="0.1.0"\nedition="2024"\n'
                else:
                    policy = str(adapter_defaults).lower()
                    files["Cargo.toml"] = files["Cargo.toml"].replace(adapter_entry, adapter_entry[:-2] + f', default-features = {policy} }}')
                    files["caller/Cargo.toml"] += '[dev-dependencies]\ndemo_inbound = { workspace = true, default-features = true }\n'
                if defaults:
                    adapter = family + "_inbound/Cargo.toml"
                    files[adapter] = files[adapter].replace('demo = { workspace = true }', 'demo = { workspace = true, default-features = true }')
                for path, text in files.items():
                    target = root / path
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_text(text)
                subprocess.run(["git", "init", "-q"], cwd=root, check=True)
                subprocess.run(["git", "add", "."], cwd=root, check=True)
                subprocess.run(["git", "-c", "user.name=Agent", "-c", "user.email=agent@example.com", "commit", "-qm", "fixture"], cwd=root, check=True)
                settings = root / "tooling/scripts/crate_moves/hex_splits/demo.toml"
                settings.parent.mkdir(parents=True)
                settings.write_text("# old settings\n")
                subprocess.run(["git", "add", "."], cwd=root, check=True)
                subprocess.run(["git", "-c", "user.name=Agent", "-c", "user.email=agent@example.com", "commit", "-qm", "settings"], cwd=root, check=True)
                settings.write_text("# replayed settings\n")
                original_run = split.run
                def run(*args, **kwargs):
                    if args[0] == "rustfmt":
                        return None
                    return original_run(*args, **kwargs)
                with patch.object(split, "ROOT", str(root)), patch.object(split, "run", side_effect=run), patch.object(
                    sys, "argv", ["split_hex_crate.py", "--normalize", "--no-fixup", "--replay-settings", family]
                ), patch.object(split, "SPLITS", str(settings.parent)), contextlib.redirect_stdout(io.StringIO()):
                    # normalize's relative paths use the repository cwd as well
                    # as ROOT, just like the command-line entry point.
                    import os
                    previous = os.getcwd()
                    try:
                        os.chdir(root)
                        split.main()
                    finally:
                        os.chdir(previous)
                self.assertFalse((root / (family + "_inbound")).exists())
                members = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["members"]
                self.assertTrue({family, family + "/core", family + "/inbound"}.issubset(members))
                inbound = tomllib.loads((root / family / "inbound/Cargo.toml").read_text())
                self.assertIn("demo_core", inbound["dependencies"])
                self.assertNotIn("demo", inbound["dependencies"])
                self.assertFalse(inbound["dependencies"]["demo_core"]["default-features"])
                self.assertEqual("default" in inbound["dependencies"]["demo_core"].get("features", []), defaults)
                self.assertIn("demo_core::Value", (root / family / "inbound/src/lib.rs").read_text())
                facade = tomllib.loads((root / family / "Cargo.toml").read_text())
                self.assertIn("demo_inbound/default", facade["features"]["inbound"])
                caller = tomllib.loads((root / "caller/Cargo.toml").read_text())
                if adapter_defaults is not None:
                    self.assertEqual(caller["dependencies"]["demo_inbound"].get("default-features", False), adapter_defaults)
                    self.assertTrue(caller["dev-dependencies"]["demo_inbound"]["default-features"])
                workspace = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]
                self.assertFalse(workspace["dependencies"]["demo_inbound"]["default-features"])
                self.assertNotIn("pub use crate::Value;", (root / family / "core/src/lib.rs").read_text())


class Replay(unittest.TestCase):
    def test_settings_are_exactly_restored_and_staged(self):
        import os
        for case in ("tracked", "new", "absent"):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                settings_dir = root / "tooling/scripts/crate_moves/hex_splits"
                settings_dir.mkdir(parents=True)
                setting = settings_dir / "demo.toml"
                patch_file = settings_dir / "demo.patch"
                if case != "new":
                    setting.write_text("# stale settings\n")
                    patch_file.write_text("stale patch\n")
                adapter = root / "crates/test/demo_inbound/Cargo.toml"
                adapter.parent.mkdir(parents=True)
                adapter.write_text('[package]\nname = "demo_inbound"\nversion = "0.1.0"\n')
                (root / "unrelated.txt").write_text("baseline\n")
                def git(*args):
                    return subprocess.check_output(["git", *args], cwd=root, text=True)
                git("init", "-q")
                git("config", "diff.renames", "true")
                git("add", ".")
                git("-c", "user.name=Agent", "-c", "user.email=agent@example.com", "commit", "-qm", "base")
                base = git("rev-parse", "HEAD").strip()
                if case == "absent":
                    setting.unlink()
                    patch_file.unlink()
                else:
                    setting.write_text("# original split settings\n")
                    patch_file.write_text("original patch\n")
                nested = root / "crates/test/demo/inbound/Cargo.toml"
                nested.parent.mkdir(parents=True)
                adapter.rename(nested)
                core = root / "crates/test/demo/core/Cargo.toml"
                core.parent.mkdir(parents=True)
                core.write_text('[package]\nname = "demo_core"\nversion = "0.1.0"\n')
                git("add", "-A")
                git("-c", "user.name=Agent", "-c", "user.email=agent@example.com", "commit", "-qm", "split")
                original = git("rev-parse", "HEAD").strip()
                git("checkout", "-q", "--detach", base)
                original_run = subprocess.run
                def run(command, **kwargs):
                    if command[0] == sys.executable:
                        self.assertIn("--replay-settings", command)
                        self.assertIn("--normalize", command)
                        self.assertEqual(setting.exists(), case != "absent")
                        self.assertEqual(patch_file.exists(), case != "absent")
                        if setting.exists():
                            self.assertEqual(setting.read_text(), "# original split settings\n")
                            self.assertEqual(patch_file.read_text(), "original patch\n")
                        split.require_clean("demo", replay_settings=True)
                        # The narrow exception cannot hide unrelated edits.
                        (root / "unrelated.txt").write_text("changed\n")
                        with self.assertRaises(SystemExit):
                            split.require_clean("demo", replay_settings=True)
                        (root / "unrelated.txt").write_text("baseline\n")
                        return None
                    if command[0] == "cargo":
                        return None
                    return original_run(command, **kwargs)
                previous = os.getcwd()
                try:
                    os.chdir(root)
                    with patch.object(split, "ROOT", str(root)), patch.object(
                        replay, "__file__", str(root / "tooling/scripts/crate_moves/replay_hex_split.py")
                    ), patch.object(sys, "argv", ["replay_hex_split.py", original]), patch.object(
                        subprocess, "run", side_effect=run
                    ), contextlib.redirect_stdout(io.StringIO()):
                        replay.main()
                finally:
                    os.chdir(previous)
                staged = git("diff", "--cached", "--name-only").splitlines()
                self.assertIn("tooling/scripts/crate_moves/hex_splits/demo.toml", staged)
                self.assertIn("tooling/scripts/crate_moves/hex_splits/demo.patch", staged)
                self.assertNotIn("unrelated.txt", staged)


class Moves(unittest.TestCase):
    def test_parent_destination_precedes_extra_modules(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            files = {
                "crate/src/domain/lib.rs": "pub mod model;\n",
                "crate/src/domain/model.rs": 'pub struct Model;\nfn f(value: S) { match value { S { field, .. } => {} } }\nconst P: &str = "..";\n',
                "crate/src/testing.rs": "pub fn test_helper() {}\n",
                "crate/src/testing/fixtures.rs": "pub fn fixture() {}\n",
            }
            for path, text in files.items():
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(text)
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            subprocess.run(["git", "add", "."], cwd=root, check=True)
            mapping = root / "moves.txt"
            mapping.write_text(
                "crate/src/domain crate/core/src\n"
                "crate/src/testing.rs crate/core/src/testing.rs\n"
                "crate/src/testing crate/core/src/testing\n"
            )
            subprocess.run([sys.executable, str(Path(split.HERE) / "move_crates.py"), str(mapping)], cwd=root, check=True, capture_output=True)
            self.assertEqual((root / "crate/core/src/model.rs").read_text(), files["crate/src/domain/model.rs"])
            self.assertEqual((root / "crate/core/src/testing/fixtures.rs").read_text(), files["crate/src/testing/fixtures.rs"])
            self.assertFalse(any(path.name.isdigit() for path in (root / "crate/core/src").iterdir()))


class Members(unittest.TestCase):
    def test_alias_and_unused_facades_can_register_their_layers(self):
        directory = "crates/test/demo"
        for entry in (
            'demo = { path = "crates/test/demo" }',
            'alias = { package = "demo", path = "crates/test/demo" }',
            '',
        ):
            with self.subTest(entry=entry):
                documents = {"Cargo.toml": '[workspace]\nmembers = [\n  "crates/test/demo",\n]\n[workspace.dependencies]\n' + entry + '\n'}
                with patch.object(split, "read", side_effect=lambda p: documents[p]), patch.object(
                    split, "write", side_effect=lambda p, t: documents.__setitem__(p, t)
                ):
                    split.insert_members(directory, "demo", ["core"], {"core": "demo_core"})
                workspace = tomllib.loads(documents["Cargo.toml"])["workspace"]
                self.assertIn(directory + "/core", workspace["members"])
                self.assertEqual(workspace["dependencies"]["demo_core"], {"path": directory + "/core", "default-features": False})

    def test_implicit_members_are_added_once(self):
        documents = {"Cargo.toml": '[workspace]\nmembers = [\n  "caller",\n]\n[workspace.dependencies]\n'}
        with patch.object(split, "read", side_effect=lambda p: documents[p]), patch.object(
            split, "write", side_effect=lambda p, t: documents.__setitem__(p, t)
        ):
            split.insert_workspace_members(["crates/test/demo", "crates/test/demo/core"])
            split.insert_workspace_members(["crates/test/demo", "crates/test/demo/core"])
        members = tomllib.loads(documents["Cargo.toml"])["workspace"]["members"]
        self.assertEqual(members.count("crates/test/demo"), 1)
        self.assertEqual(members.count("crates/test/demo/core"), 1)

    def test_services_are_rejected_before_any_read_or_write(self):
        with patch.object(sys, "argv", ["split_hex_crate.py", "services/example"]), patch.object(
            split, "read"
        ) as read:
            with self.assertRaisesRegex(SystemExit, "only canonical crates/"):
                split.main()
            read.assert_not_called()


if __name__ == "__main__":
    unittest.main()
