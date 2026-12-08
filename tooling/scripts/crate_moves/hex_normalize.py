"""Complete partial families using the same splitter and path mover."""
import os
import re
import sys
import tomllib

from hex_split_manifest import deps_toml, features_toml, toml_value


def normalize(split, directory, package, flags):
    siblings = {
        part: f"{directory}_{part}"
        for part in ("inbound", "outbound")
        if os.path.isfile(f"{directory}_{part}/Cargo.toml")
    }
    if not siblings:
        raise SystemExit("--normalize requires an existing sibling adapter crate")
    for part, path in siblings.items():
        manifest = tomllib.loads(split.read(f"{path}/Cargo.toml"))
        if manifest["package"]["name"] != f"{package}_{part}":
            raise SystemExit(f"unexpected package in {path}")

    _, original_items = split.parse_lib(split.read(f"{directory}/src/lib.rs"))
    argv = sys.argv
    try:
        replay_flags = ["--replay-settings"] if "--replay-settings" in flags else []
        sys.argv = [argv[0], "--domain-only", "--no-fixup", *replay_flags, directory]
        split.main()
    finally:
        sys.argv = argv

    # Adapters used the old facade's root aliases as well as its domain
    # module. Preserve those aliases on the core so imports can move inward.
    core_lib = f"{directory}/core/src/lib.rs"
    core = split.read(core_lib)
    for item in original_items:
        if item.kind != "use":
            continue
        match = re.match(r"pub use (\w+)::", item.text)
        if not match or match[1] in ("inbound", "outbound"):
            continue
        exported = re.sub(r"\b(domain|crate::domain)::", "crate::", item.text)
        if re.fullmatch(r"pub use crate::(?:\w+|\{[\w,\s]+\});", exported):
            continue
        core += "\n" + exported + "\n"
    split.write(core_lib, core)

    map_path = f".normalize_hex.{package}.map"
    split.write(map_path, "".join(f"{old} {directory}/{part}\n" for part, old in siblings.items()))
    try:
        split.run(sys.executable, os.path.join(split.HERE, "move_crates.py"), map_path)
    finally:
        os.remove(map_path)

    split.insert_workspace_members([f"{directory}/{part}" for part in siblings])

    for part in siblings:
        path = f"{directory}/{part}"
        manifest_path = f"{path}/Cargo.toml"
        manifest = split.read(manifest_path)
        original = tomllib.loads(manifest)
        manifest = re.sub(rf"(?m)^{re.escape(package)}\s*=", f"{package}_core =", manifest)
        manifest = manifest.replace(f'"{package}/', f'"{package}_core/')
        core_features = tomllib.loads(split.read(f"{directory}/core/Cargo.toml")).get("features", {})
        for table in ("dependencies", "dev-dependencies"):
            old = original.get(table, {}).get(package)
            if old is None:
                continue
            spec = dict(old)
            workspace = tomllib.loads(split.read("Cargo.toml"))["workspace"]
            root_dependency = workspace.get("dependencies", {}).get(package, {})
            inherited_defaults = True
            if spec.get("workspace"):
                inherited_defaults = root_dependency.get("default-features", True)
            defaults = spec.get("default-features", inherited_defaults)
            spec["default-features"] = False
            if defaults and "default" in core_features:
                spec["features"] = list(dict.fromkeys(spec.get("features", []) + ["default"]))
            # Each table has the same package key; replacing in table scope
            # preserves differing dev features and optionality.
            pattern = rf"(?ms)(^\[{table}\]\n.*?)(?=^\[|\Z)"
            manifest = re.sub(pattern, lambda m: re.sub(
                rf"(?m)^{package}_core\s*=\s*\{{[^}}]*\}}",
                f"{package}_core = {toml_value(spec)}", m[0],
            ), manifest)
        split.write(manifest_path, manifest)
        for source in split.git_files(path):
            if not source.endswith(".rs"):
                continue
            text = split.read(source)
            text = re.sub(rf"\b{package}::domain::", f"{package}_core::", text)
            text = re.sub(rf"\b{package}::", f"{package}_core::", text)
            split.write(source, text)

    facade_path = f"{directory}/Cargo.toml"
    facade = tomllib.loads(split.read(facade_path))
    features = facade.setdefault("features", {})
    deps = facade.setdefault("dependencies", {})
    lib = split.read(f"{directory}/src/lib.rs")
    for part in siblings:
        name = f"{package}_{part}"
        adapter = tomllib.loads(split.read(f"{directory}/{part}/Cargo.toml"))
        adapter_features = adapter.get("features", {})
        deps[name] = {"workspace": True, "optional": True, "default-features": False}
        features[part] = [f"dep:{name}"]
        if "default" in adapter_features:
            features[part].append(f"{name}/default")
        for feature in list(features):
            if feature != "default" and feature in adapter_features:
                features[feature].append(f"{name}?/{feature}")
        lib += f'\n/// The {part} adapters.\n#[cfg(feature = "{part}")]\npub use {name} as {part};\n'
        preserve_adapter_defaults(split, name, f"{directory}/{part}")

    # Keep the package/bin/metadata portion produced by the splitter;
    # replace only its generated feature/dependency sections.
    text = split.read(facade_path)
    text = re.sub(r"(?ms)^\[features\]\n.*?(?=^\[|\Z)", "", text)
    text = re.sub(r"(?ms)^\[dependencies\]\n.*?(?=^\[|\Z)", "", text)
    text += "\n" + features_toml(features) + "\n" + deps_toml("dependencies", deps)
    split.write(facade_path, text)
    split.write(f"{directory}/src/lib.rs", lib)
    split.update_group_guide(directory, list(siblings), {p: f"{package}_{p}" for p in siblings})
    libs = [core_lib, f"{directory}/src/lib.rs"]
    libs += [f"{directory}/{part}/src/lib.rs" for part in siblings]
    split.run("rustfmt", "--edition", "2024", *libs)
    split.run("git", "add", "-u")
    split.run("git", "add", "-A", directory)
    patch_path = os.path.join(split.SPLITS, f"{package}.patch")
    if "--no-fixup" not in flags and os.path.exists(patch_path):
        split.run("git", "apply", "--index", "--whitespace=nowarn", patch_path)
    print(f"normalized {package}: nested adapters depend on {package}_core")


def preserve_adapter_defaults(split, name, directory):
    """Disable root defaults while retaining each existing caller's policy."""
    root = split.read("Cargo.toml")
    dependencies = tomllib.loads(root)["workspace"].get("dependencies", {})
    entry = dict(dependencies.get(name, {"path": directory}))
    inherited_defaults = entry.get("default-features", True)
    for path in split.git_files("."):
        if not path.endswith("Cargo.toml") or path == "Cargo.toml":
            continue
        text = split.read(path)
        pattern = rf"(?m)^({re.escape(name)}\s*=\s*\{{)([^}}]*)(\}})"
        def preserve(match):
            if not inherited_defaults or "workspace" not in match[2] or "default-features" in match[2]:
                return match[0]
            return match[1] + match[2].rstrip() + ", default-features = true " + match[3]
        changed = re.sub(pattern, preserve, text)
        if changed != text:
            split.write(path, changed)
    entry["default-features"] = False
    replacement = f"{name} = {toml_value(entry)}"
    root, count = re.subn(rf"(?m)^{re.escape(name)}\s*=\s*\{{[^}}]*\}}", replacement, root)
    if not count:
        root = root.replace("[workspace.dependencies]\n", "[workspace.dependencies]\n" + replacement + "\n", 1)
    split.write("Cargo.toml", root)
