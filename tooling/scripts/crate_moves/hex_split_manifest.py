"""Cargo manifests and feature forwarding for the hex crate splitter."""
import os
import re

CFG_FEATURE = re.compile(r'feature\s*=\s*"([^"]+)"')

def toml_value(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return str(v)
    if isinstance(v, str):
        return '"' + v.replace("\\", "\\\\").replace('"', '\\"') + '"'
    if isinstance(v, list):
        return "[" + ", ".join(toml_value(x) for x in v) + "]"
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{toml_key(k)} = {toml_value(x)}" for k, x in v.items()) + " }"
    raise TypeError(v)


def toml_key(k):
    return k if re.fullmatch(r"[A-Za-z0-9_-]+", k) else toml_value(k)


def toml_table(name, table):
    """A table of scalars and inline values; nested tables become their own."""
    lines = [f"[{name}]"]
    subs = []
    for k, v in table.items():
        if isinstance(v, dict) and name not in DEP_TABLE_NAMES and not name.endswith("dependencies"):
            subs.append((f"{name}.{toml_key(k)}", v))
        else:
            lines.append(f"{toml_key(k)} = {toml_value(v)}")
    out = "\n".join(lines) + "\n"
    for n, t in subs:
        out += "\n" + toml_table(n, t)
    return out


DEP_TABLE_NAMES = ("dependencies", "dev-dependencies", "build-dependencies")


def features_toml(features):
    lines = ["[features]"]
    for k, v in features.items():
        if len(v) <= 3:
            lines.append(f"{toml_key(k)} = {toml_value(v)}")
        else:
            lines.append(f"{toml_key(k)} = [")
            lines += [f"  {toml_value(x)}," for x in v]
            lines.append("]")
    return "\n".join(lines) + "\n"


def deps_toml(name, deps):
    if not deps:
        return ""
    return toml_table(name, dict(sorted(deps.items(), key=lambda kv: (kv[0] != "workspace-hack", kv[0]))))


# ---------------------------------------------------------------- Rust paths


def lib_name(pkg):
    return pkg.replace("-", "_")


def is_test_file(path):
    return bool(re.search(r"(^|/)(tests?|test_\w+|\w+_tests?)(\.rs$|/)", path))


def dep_used(ident, text):
    i = re.escape(ident)
    return bool(
        re.search(rf"(?<![\w$]){i}(::|!)", text)
        or re.search(rf"\buse\s+(::)?{i}\b", text)
        or re.search(rf"\bextern\s+crate\s+{i}\b", text)
    )


def feature_closure(features, start):
    seen, todo = set(), list(start)
    while todo:
        f = todo.pop()
        if f in seen:
            continue
        seen.add(f)
        for e in features.get(f, []):
            if not e.startswith("dep:") and "/" not in e:
                todo.append(e)
    return seen


def activated_deps(features, names):
    """Optional dependencies that the features `names` (closed) turn on."""
    out = set()
    for f in names:
        for e in features.get(f, []):
            if e.startswith("dep:"):
                out.add(e[4:])
            elif "/" in e and "?/" not in e:
                out.add(e.split("/")[0])
    return out


def write_manifests(D, pkg, manifest, parts, names, gates, part_files, facade_files, config, orig_features, *, read, write, note, root):
    deps = manifest.get("dependencies", {})
    dev = manifest.get("dev-dependencies", {})
    build = manifest.get("build-dependencies", {})
    targets = manifest.get("target", {})
    add_cfg = config.get("deps", {})
    drop_cfg = config.get("drop", {})

    # Implicit features of optional deps that no `dep:` names.
    features = {k: list(v) for k, v in orig_features.items()}
    dep_named = {e[4:] for v in features.values() for e in v if e.startswith("dep:")}
    all_normal = dict(deps)
    for t in targets.values():
        all_normal.update(t.get("dependencies", {}))
    for k, spec in all_normal.items():
        if isinstance(spec, dict) and spec.get("optional") and k not in dep_named and k not in features:
            features[k] = [f"dep:{k}"]
    for f, v in features.items():
        features[f] = [f"dep:{e}" if (e in all_normal and e not in features and "/" not in e) else e for e in v]

    def scan(files):
        normal, test = set(), set()
        cfgs = set()
        for f in files:
            if not f.endswith(".rs"):
                continue
            t = read(f)
            cfgs |= set(CFG_FEATURE.findall(t))
            for k in set(deps) | set(dev) | set(all_normal):
                if dep_used(k.replace("-", "_"), t):
                    (test if is_test_file(f) else normal).add(k)
        return normal, test, cfgs

    def rel_path(spec, from_dir, to_dir):
        if isinstance(spec, dict) and "path" in spec:
            spec = dict(spec)
            spec["path"] = os.path.relpath(os.path.normpath(os.path.join(root, from_dir, spec["path"])), os.path.join(root, to_dir))
        return spec

    def without_optional(spec):
        if isinstance(spec, dict):
            spec = {k: v for k, v in spec.items() if k != "optional"}
        return spec

    result = {}
    order = [p for p in ("core", "outbound", "inbound") if p in parts]
    for part in order + ["facade"]:
        pdir = D if part == "facade" else f"{D}/{part}"
        files = facade_files if part == "facade" else part_files[part]
        normal, test, cfgs = scan(files)
        normal |= set(add_cfg.get(part, []))
        normal -= set(drop_cfg.get(part, []))
        test -= set(drop_cfg.get(part, []))
        gate = gates.get(part, []) if part != "facade" else []
        closures = [feature_closure(features, [g]) for g in gate]
        always = set.intersection(*closures) if closures else set()
        dep_sets = [activated_deps(features, closure) for closure in closures]
        always_deps = set.intersection(*dep_sets) if dep_sets else set()
        requirements = []
        for closure, active_deps in zip(closures, dep_sets):
            pairs = set()
            for feature in closure:
                for entry in features.get(feature, []):
                    if "/" not in entry:
                        continue
                    dependency, needed = entry.replace("?/", "/").split("/", 1)
                    optional_dep = isinstance(all_normal.get(dependency), dict) and all_normal[dependency].get("optional")
                    if not optional_dep or dependency in active_deps:
                        pairs.add((dependency, needed))
            requirements.append(pairs)
        guaranteed = set.intersection(*requirements) if requirements else set()

        def gated_spec(key, spec):
            spec = rel_path(spec, D, pdir)
            if key in always_deps:
                spec = without_optional(spec)
            needed = sorted(feature for dependency, feature in guaranteed if dependency == key)
            if needed:
                spec = dict(spec) if isinstance(spec, dict) else {"version": spec}
                spec["features"] = list(dict.fromkeys(spec.get("features", []) + needed))
            return spec

        pdeps, pdev, pbuild, ptargets = {}, {}, {}, {}
        optional = set()
        for k, spec in deps.items():
            if k == "workspace-hack":
                continue
            if k in normal:
                s = gated_spec(k, spec)
                pdeps[k] = s
                if isinstance(s, dict) and s.get("optional"):
                    optional.add(k)
            elif k in test and k not in dev:
                pdev[k] = without_optional(rel_path(spec, D, pdir))
        for tname, t in targets.items():
            for k, spec in t.get("dependencies", {}).items():
                if k in normal | test:
                    ptargets.setdefault(tname, {})[k] = gated_spec(k, spec)
                    transformed = ptargets[tname][k]
                    if isinstance(transformed, dict) and transformed.get("optional"):
                        optional.add(k)
        for k, spec in dev.items():
            if k in normal | test:
                pdev[k] = rel_path(spec, D, pdir)
        if part == "facade" and os.path.exists(os.path.join(root, D, "build.rs")):
            pbuild = {k: rel_path(v, D, pdir) for k, v in build.items()}
        elif build:
            note(f"build-dependencies stay with build.rs in the facade: {sorted(build)}")
        hack = deps.get("workspace-hack")
        if hack is not None:
            pdeps["workspace-hack"] = rel_path(hack, D, pdir)

        # Family dependencies.
        family = {}
        if part == "facade":
            for p in parts:
                family[names[p]] = {"workspace": True, "default-features": False}
                if gates.get(p):
                    family[names[p]]["optional"] = True
                    optional.add(names[p])
        else:
            for p in parts:
                if p == part:
                    continue
                if part == "core":
                    if dep_used(lib_name(names[p]), "\n".join(read(f) for f in files if f.endswith(".rs"))):
                        note(f"{names['core']} names {names[p]} (in tests?); move that code out of the core")
                    continue
                text_all = {t: "\n".join(read(f) for f in files if f.endswith(".rs") and is_test_file(f) == t) for t in (False, True)}
                if p == "core" or dep_used(lib_name(names[p]), text_all[False]):
                    family[names[p]] = {"workspace": True, "default-features": False}
                    if p == "inbound" and part == "outbound":
                        note(f"{names['outbound']} names {names['inbound']}; outbound may not depend on inbound")
                elif dep_used(lib_name(names[p]), text_all[True]):
                    pdev[names[p]] = {"workspace": True, "default-features": False}

        # Features.
        known = set(pdeps) | set(family) | {k for t in ptargets.values() for k in t}

        def dep_opt(k):
            return k in optional

        result_features = {}
        if part == "facade":
            for f, entries in features.items():
                new = []
                for e in entries:
                    if e.startswith("dep:"):
                        if e[4:] in pdeps:
                            new.append(e)
                    elif "/" in e:
                        d = e.split("?/")[0].split("/")[0]
                        if d in pdeps:
                            new.append(e)
                    else:
                        new.append(e)
                for p in parts:
                    pf = result[p]["features"]
                    if f in gates.get(p, []):
                        new.append(f"dep:{names[p]}")
                    if f in pf:
                        new.append(f"{names[p]}/{f}" if not gates.get(p) or f in gates[p] else f"{names[p]}?/{f}")
                result_features[f] = new
        else:
            cand = features
            keep = {}
            for f, entries in cand.items():
                new = []
                for e in entries:
                    if e.startswith("dep:"):
                        if e[4:] in known and dep_opt(e[4:]):
                            new.append(e)
                    elif "/" in e:
                        d = e.split("?/")[0].split("/")[0]
                        if d in known:
                            q = "?/" if "?/" in e and dep_opt(d) else "/"
                            new.append(d + q + e.split("/", 1)[1].lstrip("/") if "?/" not in e else d + q + e.split("?/", 1)[1])
                    else:
                        new.append(("ref", e))
                keep[f] = new
            sib = {p: result[p]["features"] for p in result if p in family_parts(part)}
            # A feature belongs to this layer when its sources test it or it
            # turns on one of the layer's dependencies; references to other
            # features only follow it.
            kept = {f for f, v in keep.items() if f in cfgs or any(not isinstance(e, tuple) for e in v)}
            # Retain the intermediate features that activate a kept feature,
            # including features forwarded to the core. Repeat for chains.
            sibling_features = {f for p, sf in sib.items() if names[p] in family for f in sf}
            while True:
                expanded = kept | {
                    f for f, entries in keep.items()
                    if any(isinstance(e, tuple) and e[1] in kept | sibling_features for e in entries)
                }
                if expanded == kept:
                    break
                kept = expanded
            for f in sorted(kept, key=list(features).index):
                new = []
                for e in keep[f]:
                    if isinstance(e, tuple):
                        r = e[1]
                        if r in kept:
                            new.append(r)
                        else:
                            for p, sf in sib.items():
                                if names[p] in family and r in sf:
                                    new.append(f"{names[p]}/{r}")
                    else:
                        new.append(e)
                for p, sf in sib.items():
                    if names[p] in family and f in sf and f"{names[p]}/{f}" not in new:
                        new.append(f"{names[p]}/{f}")
                result_features[f] = list(dict.fromkeys(new))
            # The family crates this layer needs whenever it compiles.
            for p in list(family):
                sp = [x for x in parts if names[x] == p][0]
                need = sorted(f for f in always if f in result[sp]["features"]) if sp in result else []
                if need:
                    family[p]["features"] = need
        pdeps.update(family)
        result[part] = {"deps": pdeps, "dev": pdev, "build": pbuild, "targets": ptargets, "features": result_features}

    pkg_table = dict(manifest["package"])
    for part in parts + ["facade"]:
        r = result[part]
        t = dict(pkg_table)
        if part != "facade":
            t["name"] = names[part]
            for k in ("build", "autobins", "autoexamples", "autotests", "autobenches", "default-run", "readme"):
                t.pop(k, None)
        out = toml_table("package", {k: v for k, v in t.items() if not isinstance(v, dict)})
        meta = t.get("metadata")
        if part == "facade" and "lib" in manifest:
            out += "\n" + toml_table("lib", manifest["lib"])
        if part == "facade":
            for arr in ("bin", "example", "test", "bench"):
                for entry in manifest.get(arr, []):
                    out += f"\n[[{arr}]]\n" + "".join(f"{toml_key(k)} = {toml_value(v)}\n" for k, v in entry.items())
        if r["features"]:
            out += "\n" + features_toml(r["features"])
        out += "\n" + deps_toml("dependencies", r["deps"])
        if r["dev"]:
            out += "\n" + deps_toml("dev-dependencies", r["dev"])
        if r["build"]:
            out += "\n" + deps_toml("build-dependencies", r["build"])
        for tname, td in r["targets"].items():
            out += "\n" + deps_toml(f"target.{toml_value(tname) if not tname.startswith(chr(39)) else tname}.dependencies", td)
        if isinstance(meta, dict):
            shear = meta.get("cargo-shear", {}).get("ignored")
            if shear:
                mine = [d for d in shear if d in r["deps"] or d in r["dev"]]
                if mine:
                    out += "\n" + toml_table("package.metadata.cargo-shear", {"ignored": mine})
        if "lints" in manifest:
            out += "\n" + toml_table("lints", manifest["lints"])
        write(f"{D}/Cargo.toml" if part == "facade" else f"{D}/{part}/Cargo.toml", out)


def family_parts(part):
    return {"core": [], "outbound": ["core"], "inbound": ["core", "outbound"]}[part]
