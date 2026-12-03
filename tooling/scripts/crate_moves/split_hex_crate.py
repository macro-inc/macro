#!/usr/bin/env python3
"""Split a hexagonal crate into <name>_core, <name>_inbound, <name>_outbound
and a thin <name> facade, nested in the crate's folder.

usage (from the repository root, inside `nix develop` for rustfmt):
  split_hex_crate.py crates/<group>/<name>             split, then apply the fixup patch
  split_hex_crate.py --no-fixup crates/<group>/<name>  split only, to write a new fixup
  split_hex_crate.py --normalize crates/<group>/<name>  complete a partial family
  split_hex_crate.py --save-fixup crates/<group>/<name>
        write hex_splits/<name>.patch: the unstaged diff on top of the staged
        script output (generated files left out)

The crate must have src/domain(.rs), or [place] its flat domain modules in
"core"; src/inbound(.rs), src/outbound(.rs) or a [place]d adapter module
become adapter crates, and a crate with none gets only its core. Afterwards:

  crates/<group>/<name>/            the facade: `pub use <name>_core as domain;`
                                    and feature-gated `inbound`/`outbound`
                                    re-exports, the crate's features, bins,
                                    examples, integration tests and AGENTS.md
  crates/<group>/<name>/core/       <name>_core: was src/domain
  crates/<group>/<name>/inbound/    <name>_inbound: was src/inbound
  crates/<group>/<name>/outbound/   <name>_outbound: was src/outbound

Callers keep their dependency, features and `<name>::domain::...` paths.

What it does, deterministically from the crate's current state:
  1. Moves each layer (and the extra top-level modules and data it owns) with
     move_crates.py, so every relative path into or out of the moved files
     (include_str!, sqlx fixtures, CARGO_MANIFEST_DIR, docs) is rewritten.
  2. Rewrites `crate::domain|inbound|outbound|<module>|<root re-export>`
     paths into `crate::` or the owning layer crate.
  3. Writes each layer crate's Cargo.toml: the dependencies its sources name
     (test-only ones as dev-dependencies), its share of the features, and
     its dependency on the core. The facade keeps every feature and forwards
     it to the layer crates that have it.
  4. Adds the members, AGENTS.md stubs with CLAUDE.md symlinks, and points
     the facade's AGENTS.md at the new paths. Runs rustfmt on the result.
  5. Applies tooling/scripts/crate_moves/hex_splits/<name>.patch, if any.

Then run `cargo x deps` and commit. Everything the script cannot do (an impl
the orphan rule now forbids, a `pub(crate)` item another layer uses, a test
that moves) goes in the fixup patch. Per-crate settings go in
hex_splits/<name>.toml:

  [place]                 # where a top-level module or crate-root item goes
  testing = "core"        # core | inbound | outbound | facade
  api = "inbound"         # an explicit module placement can create this adapter
  "fixtures" = "outbound" # non-src files and directories too
  [deps]
  core = ["serde"]        # dependencies the scan cannot see (macro-generated paths)
  [drop]
  core = ["sqlx"]         # dependencies the scan sees but the layer does not use

The report at the end lists what needs a fixup.
"""
import textwrap
import os
import fnmatch
import shutil
import tempfile
import re
import subprocess
import sys
import tomllib

import hex_split_manifest as manifests
from hex_split_manifest import CFG_FEATURE, activated_deps, dep_used, feature_closure, lib_name

ROOT = os.getcwd()
HERE = os.path.dirname(os.path.abspath(__file__))
SPLITS = os.path.join(HERE, "hex_splits")
LAYERS = ("domain", "inbound", "outbound")
PART_OF = {"domain": "core", "inbound": "inbound", "outbound": "outbound"}
LAYER_OF = {part: layer for layer, part in PART_OF.items()}
PARTS = ("core", "inbound", "outbound")
ROLE = {
    "core": "the domain: models, ports and services. No I/O",
    "inbound": "the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core",
    "outbound": "the outbound adapters behind the core's ports: storage, queues and external clients",
}
GENERATED = ("Cargo.lock", "Cargo.toml", "crates/workspace-hack/", ".github/workspace-dep-closures.json")

report = []


def note(msg):
    report.append(msg)


def run(*cmd, **kw):
    return subprocess.run(cmd, cwd=ROOT, check=True, text=True, **kw)


def git_files(path):
    out = subprocess.check_output(["git", "ls-files", "-z", path], cwd=ROOT, text=True)
    return [f for f in out.split("\0") if f]


def read(p):
    with open(os.path.join(ROOT, p)) as fh:
        return fh.read()


def write(p, text):
    full = os.path.join(ROOT, p)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w") as fh:
        fh.write(text)


# ---------------------------------------------------------------- lib.rs


class Item:
    """One top-level piece of lib.rs: its outer attributes and doc comments
    (`attrs`, a list of lines) and its text."""

    def __init__(self, attrs, text, kind, name=None):
        self.attrs, self.text, self.kind, self.name = attrs, text, kind, name


MOD_DECL = re.compile(r"^(pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;\s*$")
ITEM_NAME = re.compile(
    r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+|const\s+|unsafe\s+)*(fn|struct|enum|trait|type|const|static|union|mod)\s+(\w+)"
)
MACRO_RULES = re.compile(r"^macro_rules!\s*(\w+)")


def bracket_balance(s):
    # Rough: ignores brackets in strings, which lib.rs headers rarely have.
    return s.count("(") + s.count("[") + s.count("{") - s.count(")") - s.count("]") - s.count("}")


def parse_lib(text):
    """Split lib.rs into the header (inner attributes and `//!` docs) and
    items. Each item keeps the attributes and comments above it."""
    lines = text.splitlines()
    header, items, i = [], [], 0
    while i < len(lines):
        s = lines[i].strip()
        if s.startswith("//!") or s == "":
            header.append(lines[i])
            i += 1
        elif s.startswith("//") and not s.startswith("///"):
            # Explanations before crate attributes belong to the header. Keep
            # comments before ordinary items in the item pass as before.
            end = i
            while end < len(lines):
                trivia = lines[end].strip()
                if trivia and not (trivia.startswith("//") and not trivia.startswith("///")):
                    break
                end += 1
            if end == len(lines) or not lines[end].strip().startswith("#!["):
                break
            header.extend(lines[i:end])
            i = end
        elif s.startswith("#!["):
            bal = bracket_balance(lines[i])
            header.append(lines[i])
            i += 1
            while bal > 0 and i < len(lines):
                bal += bracket_balance(lines[i])
                header.append(lines[i])
                i += 1
        else:
            break
    while header and header[-1].strip() == "":
        header.pop()
    attrs = []
    while i < len(lines):
        line = lines[i]
        s = line.strip()
        if s == "" and not attrs:
            i += 1
            continue
        if s.startswith("#[") or s.startswith("///") or (s.startswith("//") and not s.startswith("//!")):
            if s.startswith("#["):
                bal = bracket_balance(line)
                attrs.append(line)
                i += 1
                while bal > 0 and i < len(lines):
                    bal += bracket_balance(lines[i])
                    attrs.append(lines[i])
                    i += 1
            else:
                attrs.append(line)
                i += 1
            continue
        if s == "":
            # A blank line between comments and the next item: keep the comments with it.
            i += 1
            continue
        # An item: read until brackets balance and it ends with `;` or `}`.
        start = i
        bal = 0
        while i < len(lines):
            bal += bracket_balance(lines[i])
            i += 1
            t = lines[i - 1].rstrip()
            if bal <= 0 and (t.endswith(";") or t.endswith("}")):
                break
        body = "\n".join(lines[start:i])
        first = lines[start].strip()
        m = MOD_DECL.match(first)
        if m and i - start == 1:
            items.append(Item(attrs, body, "mod", m.group(2)))
        elif re.match(r"^(pub(\([^)]*\))?\s+)?use\b", first):
            items.append(Item(attrs, body, "use"))
        else:
            m = ITEM_NAME.match(first) or MACRO_RULES.match(first)
            name = m.groups()[-1] if m else None
            items.append(Item(attrs, body, "item", name))
        attrs = []
    if attrs:
        items.append(Item(attrs, "", "trailing"))
    return header, items


def gate_of(attrs):
    """The features that gate a `mod` line: `#[cfg(feature = "x")]` or
    `#[cfg(any(feature = "a", feature = "b"))]`. Empty when ungated."""
    cfgs = [a for a in split_attrs(attrs) if re.match(r"^\s*#\[cfg\(", a)]
    if not cfgs:
        return []
    if len(cfgs) > 1:
        raise SystemExit(f"unsupported gate (several cfgs): {cfgs}")
    inner = re.sub(r"\s+", "", cfgs[0])[len("#[cfg("):-2]
    m = re.fullmatch(r'feature="([^"]+)"', inner) or re.fullmatch(r'any\(((?:feature="[^"]+",?)+)\)', inner)
    if not m:
        raise SystemExit(f"unsupported gate {cfgs[0].strip()}: only feature or any(feature, ...)")
    return CFG_FEATURE.findall(inner)


def split_attrs(attrs):
    """Group attribute lines into whole attributes (multi-line cfgs)."""
    out, cur, bal = [], [], 0
    for line in attrs:
        if not cur and not line.strip().startswith("#["):
            out.append(line)
            continue
        cur.append(line)
        bal += bracket_balance(line)
        if bal <= 0:
            out.append("\n".join(cur))
            cur, bal = [], 0
    if cur:
        out.append("\n".join(cur))
    return out


def cfg_text(attrs):
    cfgs = [a for a in split_attrs(attrs) if re.match(r"^\s*#\[cfg\(", a)]
    return [re.sub(r"\s+", " ", c.strip())[len("#[cfg("):-2].strip() for c in cfgs]


# ---------------------------------------------------------------- Cargo.toml


def split_top(s):
    """Split on commas at brace depth 0."""
    out, depth, cur = [], 0, ""
    for ch in s:
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur)
            cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur)
    return [x.strip() for x in out if x.strip()]


class Resolver:
    """Maps `crate::<first>::<rest>` in a layer's sources to its new home."""

    def __init__(self, name, owner_of_module, root_reexports, facade_items):
        self.name = name
        self.owner_of_module = owner_of_module  # first segment -> (part, prefix)
        self.root_reexports = root_reexports  # name -> (part, path)
        self.facade_items = facade_items

    def target(self, part, first):
        """(crate path for `part`'s sources, path prefix) for `crate::first`,
        or None when it is not a layer, moved module or re-export."""
        if first in self.owner_of_module:
            owner, prefix = self.owner_of_module[first]
        elif first in self.root_reexports:
            owner, prefix = self.root_reexports[first]
        else:
            return None
        if owner == "facade":
            return None
        krate = "crate" if owner == part else lib_name(f"{self.name}_{owner}")
        return krate, prefix

    def rewrite(self, part, path, text):
        def join(krate, prefix, rest):
            p = krate
            if prefix:
                p += "::" + prefix
            if rest:
                p += "::" + rest
            return p

        # `use crate::{a::b, domain::{c, d}};` groups.
        out, pos = [], 0
        for m in re.finditer(r"\b((?:pub(?:\([^)]*\))?\s+)?use\s+)crate::\{", text):
            if m.start() < pos:
                continue
            start = m.end() - 1
            depth, j = 0, start
            while j < len(text):
                if text[j] == "{":
                    depth += 1
                elif text[j] == "}":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            end = text.index(";", j) + 1
            groups = {}
            for it in split_top(text[start + 1 : j]):
                first = re.match(r"\w+", it).group(0) if re.match(r"\w+", it) else None
                rest = it[len(first) :].lstrip(":") if first else it
                tgt = self.target(part, first) if first else None
                if tgt is None:
                    groups.setdefault("crate", []).append(it)
                    continue
                krate, prefix = tgt
                if not rest or rest.startswith(" as "):
                    alias = rest[4:].strip() if rest.startswith(" as ") else first
                    base = join(krate, prefix, "")
                    groups.setdefault(("alias", base, alias), [])
                    continue
                base = join(krate, prefix, "")
                groups.setdefault(base, []).append(rest)
            stmts = []
            for key, items in groups.items():
                if isinstance(key, tuple):
                    _, base, alias = key
                    if base == "crate" or base.split("::")[-1] != alias:
                        stmts.append(f"{m.group(1)}{base} as {alias};")
                    else:
                        stmts.append(f"{m.group(1)}{base};")
                elif len(items) == 1:
                    stmts.append(f"{m.group(1)}{key}::{items[0]};")
                else:
                    stmts.append(f"{m.group(1)}{key}::{{{', '.join(items)}}};")
            out.append(text[pos : m.start()])
            out.append("\n".join(stmts))
            pos = end
        out.append(text[pos:])
        text = "".join(out)

        # `use crate::domain;` / `use crate::domain as d;`
        def use_alias(m):
            tgt = self.target(part, m.group(2))
            if tgt is None:
                return m.group(0)
            krate, prefix = tgt
            base = krate + ("::" + prefix if prefix else "")
            alias = m.group(3) or m.group(2)
            if base == "crate" or base.split("::")[-1] != alias:
                return f"{m.group(1)}{base} as {alias};"
            return f"{m.group(1)}{base};"

        text = re.sub(r"\b((?:pub(?:\([^)]*\))?\s+)?use\s+)crate::(\w+)(?:\s+as\s+(\w+))?\s*;", use_alias, text)

        def path_sub(m):
            first = m.group(1)
            tgt = self.target(part, first)
            if tgt is None:
                if first in self.facade_items:
                    note(f"{path}: `crate::{first}` stays in the facade; move it (hex_splits [place]) or fix up")
                return m.group(0)
            krate, prefix = tgt
            tail = m.group(2) or ""
            if prefix:
                return krate + "::" + prefix + tail
            if tail:
                return krate + tail
            return krate

        text = re.sub(r"(?<![\w$:])crate::(\w+)((?:::)?)", path_sub, text)
        for m in re.finditer(r"\$crate::(domain|inbound|outbound)\b", text):
            note(f"{path}: `{m.group(0)}` in a macro; rewrite by hand")
        for m in re.finditer(r"\bsuper::(?:super::)*(domain|inbound|outbound)\b", text):
            note(f"{path}: `{m.group(0)}` climbs out of its layer; rewrite by hand")
        return text


# ---------------------------------------------------------------- features


# ---------------------------------------------------------------- main


def layer_snapshot_name(name, old_lib, new_lib, layer):
    """The name insta gives `name`, a snapshot `<old_lib>__<module path>__<test>`,
    once its module runs in `new_lib`. A module that was the `layer` module
    itself loses that segment (`demo__domain__x` becomes `demo_core__x`)."""
    prefix = old_lib + "__"
    if not name.endswith(".snap") or not name.startswith(prefix):
        return None
    rest = name[len(prefix):]
    if rest.startswith(layer + "__"):
        rest = rest[len(layer) + 2:]
    return f"{new_lib}__{rest}"


def require_clean(package, replay_settings=False):
    command = ["git", "diff", "--quiet", "HEAD", "--", "."]
    if replay_settings:
        # The replay runner checked the whole tree before restoring exactly
        # these two inputs. Every other tracked change still stops the split.
        command += [f":!tooling/scripts/crate_moves/hex_splits/{package}.{suffix}" for suffix in ("toml", "patch")]
    if subprocess.run(command, cwd=ROOT).returncode:
        raise SystemExit("the tree has uncommitted changes; commit them first")


def main():
    args = sys.argv[1:]
    flags = {a for a in args if a.startswith("--")}
    paths = [a for a in args if not a.startswith("--")]
    if len(paths) != 1:
        raise SystemExit(__doc__)
    D = paths[0].rstrip("/")
    if not D.startswith("crates/") or os.path.normpath(D) != D:
        raise SystemExit("split only canonical crates/ workspace paths")
    manifest = tomllib.loads(read(f"{D}/Cargo.toml"))
    pkg = manifest["package"]["name"]
    patch_path = os.path.join(SPLITS, f"{pkg}.patch")
    if "--save-fixup" in flags:
        save_fixup(D, pkg, patch_path)
        return
    if "--normalize" in flags:
        from hex_normalize import normalize
        normalize(sys.modules[__name__], D, pkg, flags)
        return
    for part in PARTS:
        if os.path.exists(os.path.join(ROOT, D, part)):
            raise SystemExit(f"{D}/{part} exists: already split?")
    require_clean(pkg, "--replay-settings" in flags)
    config_path = os.path.join(SPLITS, f"{pkg}.toml")
    config = tomllib.loads(read(os.path.relpath(config_path, ROOT))) if os.path.exists(config_path) else {}
    place_cfg = config.get("place", {})

    src = f"{D}/src"
    present = {}
    for layer in LAYERS:
        has_dir = os.path.isdir(os.path.join(ROOT, src, layer))
        root_file = None
        for cand in (f"{src}/{layer}.rs", f"{src}/{layer}/mod.rs"):
            if os.path.exists(os.path.join(ROOT, cand)):
                root_file = cand
        if root_file:
            present[layer] = (has_dir, root_file)
    # A domain without adapters still gets its core: the facade keeps the
    # crate's paths, and [place] can create an adapter from another module.
    parts = [PART_OF[l] for l in LAYERS if l in present]

    lib_text = read(f"{src}/lib.rs")
    header, items = parse_lib(lib_text)
    extra_mods = [it for it in items if it.kind == "mod" and it.name not in LAYERS]
    # A nonstandard adapter module can opt into its own layer without a
    # preparatory source rename that the replay pipeline could not reproduce.
    missing_parts = [
        part for part in PARTS if part not in parts
        and any(place_cfg.get(it.name) == part for it in extra_mods)
    ]
    # A crate without src/domain is hexagonal when [place] builds its core
    # from flat domain modules.
    if "core" not in parts + missing_parts:
        raise SystemExit(f"{D} is not hexagonal: has {sorted(present)}")
    parts = [part for part in PARTS if part in parts + missing_parts]
    gates = {}
    layer_items = {}
    for it in items:
        if it.kind == "mod" and it.name in present:
            gates[PART_OF[it.name]] = gate_of(it.attrs)
            layer_items[it.name] = it
    for layer in present:
        if layer not in layer_items:
            raise SystemExit(f"lib.rs does not declare `mod {layer};`")
    for part in missing_parts:
        # Keep each placed module's own cfg attributes rather than making
        # different module gates into an adapter-wide requirement.
        gates[part] = []
    orig_features = dict(manifest.get("features", {}))
    for g in sum(gates.values(), []):
        if g not in orig_features:
            raise SystemExit(f"gate feature {g} is not declared")

    workspace = tomllib.loads(read("Cargo.toml"))["workspace"]
    registered = any(fnmatch.fnmatchcase(D, path) for path in workspace.get("members", []))
    registered |= any(
        isinstance(spec, dict) and spec.get("path") == D
        for spec in workspace.get("dependencies", {}).values()
    )
    if not registered:
        raise SystemExit(f"{D} is not registered in the workspace")

    # Sources of each layer, read before moving, to place extra modules.
    def module_sources(module):
        if module in present:
            has_dir, root_file = present[module]
        else:
            has_dir = os.path.isdir(os.path.join(ROOT, src, module))
            root_file = next((
                path for path in (f"{src}/{module}/mod.rs", f"{src}/{module}.rs")
                if os.path.exists(os.path.join(ROOT, path))
            ), None)
        fs = [root_file] if root_file else []
        if has_dir:
            fs += [f for f in git_files(f"{src}/{module}") if f != root_file]
        return fs

    texts = {PART_OF[l]: "\n".join(read(f) for f in module_sources(l) if f.endswith(".rs")) for l in present}
    for part in missing_parts:
        texts[part] = "\n".join(
            read(f) for it in extra_mods if place_cfg.get(it.name) == part
            for f in module_sources(it.name) if f.endswith(".rs")
        )

    # Extra top-level modules and crate-root items.
    facade_items = {it.name for it in items if it.kind == "item" and it.name}
    owner_of_module = {}
    for layer in present:
        owner_of_module[layer] = (PART_OF[layer], "")
    for it in extra_mods:
        users = [p for p in parts if re.search(rf"(?<![\w$:])crate::{it.name}\b|crate::\{{[^;]*\b{it.name}\b", texts[p])]
        if it.name in place_cfg:
            owner = place_cfg[it.name]
        elif "core" in users:
            owner = "core"
        elif len(users) == 1:
            owner = users[0]
        elif users:
            owner = "core"
            note(f"module `{it.name}` is used by {users}; placed in core (override in hex_splits [place])")
        else:
            owner = "facade"
        if owner not in ("facade",) + tuple(parts):
            raise SystemExit(f"[place] {it.name} = {owner}: no such layer")
        owner_of_module[it.name] = (owner, it.name)
    for name in facade_items:
        if name in place_cfg:
            note(f"crate-root item `{name}` cannot be placed by the script; move it in the fixup")

    # Root re-exports in lib.rs: `pub use domain::a::B;`, `use domain::a::{B, C as D};`
    root_reexports = {}
    for it in items:
        if it.kind != "use":
            continue
        m = re.match(r"^(?:pub(?:\([^)]*\))?\s+)?use\s+(?:self::|crate::)?(\w+)::(.*);\s*$", " ".join(it.text.split()))
        if not m or m.group(1) not in owner_of_module:
            continue
        owner, prefix = owner_of_module[m.group(1)]
        rest = m.group(2)
        g = re.match(r"^(.*?)::?\{(.*)\}$", rest) or re.match(r"^\{(.*)\}$", rest)
        if g and len(g.groups()) == 2:
            base, names = g.group(1), g.group(2)
        elif g:
            base, names = "", g.group(1)
        else:
            base, names = rest.rsplit("::", 1) if "::" in rest else ("", rest)
        for n in split_top(names):
            if "{" in n:
                continue
            nm = re.match(r"^(\w+)(?:\s+as\s+(\w+))?$", n)
            if not nm:
                continue
            alias = nm.group(2) or nm.group(1)
            full = "::".join(x for x in (prefix, base, nm.group(1)) if x)
            root_reexports[alias] = (owner, full)

    # Non-src items: place by reference.
    others = sorted(x for x in os.listdir(os.path.join(ROOT, D)) if x not in ("src", "Cargo.toml", "AGENTS.md", "CLAUDE.md", "README.md"))
    file_owner = {}
    for x in others:
        if x in place_cfg:
            file_owner[x] = place_cfg[x]
            continue
        if x in (".sqlx", ".gitignore"):
            file_owner[x] = "outbound" if "outbound" in parts else "core"
            continue
        if x in ("tests", "examples", "benches", "build.rs", "justfile") or x.endswith(".md"):
            file_owner[x] = "facade"
            continue
        pat = re.compile(r'(?:include_str!|include_bytes!|CARGO_MANIFEST_DIR|fixtures|path\s*=|Path::new|concat!)[^\n]*["/]' + re.escape(x) + r'(?:/|")', re.S)
        users = [p for p in parts if pat.search(texts[p])]
        if len(users) == 1:
            file_owner[x] = users[0]
        elif users:
            raise SystemExit(f"{D}/{x} is used by {users}: choose with hex_splits [place] \"{x}\" = \"<layer>\"")
        else:
            file_owner[x] = "facade"

    names = {p: f"{pkg}_{p}" for p in parts}

    # 1. Move.
    pairs = []
    for layer, (has_dir, root_file) in present.items():
        part = PART_OF[layer]
        if has_dir:
            if os.path.exists(os.path.join(ROOT, src, layer, "lib.rs")) and not root_file.endswith("mod.rs"):
                raise SystemExit(f"{src}/{layer}/lib.rs exists; rename that module first")
            # The layer's root file becomes its crate's lib.rs in its own
            # pair, so its relative paths are rewritten from where it was.
            pairs.append((f"{src}/{layer}", f"{D}/{part}/src"))
            pairs.append((root_file, f"{D}/{part}/src/lib.rs"))
        else:
            pairs.append((root_file, f"{D}/{part}/src/lib.rs"))
    for it in extra_mods:
        owner = owner_of_module[it.name][0]
        if owner == "facade":
            continue
        for cand in (f"{src}/{it.name}.rs", f"{src}/{it.name}"):
            if os.path.exists(os.path.join(ROOT, cand)):
                pairs.append((cand, f"{D}/{owner}/src/{os.path.basename(cand)}"))
    for x, owner in file_owner.items():
        if owner != "facade":
            pairs.append((f"{D}/{x}", f"{D}/{owner}/{x}"))
    for part in parts:
        write(f"{D}/{part}/Cargo.toml", f'[package]\nname = "{names[part]}"\nversion = "0.1.0"\n')
    map_path = os.path.join(ROOT, f".split_hex_crate.{pkg}.map")
    with open(map_path, "w") as fh:
        fh.writelines(f"{a} {b}\n" for a, b in pairs)
    try:
        run(sys.executable, os.path.join(HERE, "move_crates.py"), map_path, stdout=subprocess.DEVNULL)
    finally:
        os.remove(map_path)

    # insta names a snapshot after the crate that ran it, so the snapshots
    # of each moved module follow it into its layer crate.
    for part in parts:
        for f in git_files(f"{D}/{part}"):
            name = layer_snapshot_name(os.path.basename(f), lib_name(pkg), lib_name(names[part]), LAYER_OF[part])
            if name:
                run("git", "mv", f, os.path.join(os.path.dirname(f), name))

    # 2. Libs.
    if any(l.strip().startswith("//") and not l.strip().startswith(("//!", "///")) for l in header):
        # Only newly recognized explanatory headers take this path. Preserve
        # their complete attributes and comments before generated crate docs.
        inner_attrs = [l for l in header if not l.strip().startswith("//!")]
    else:
        inner_attrs = [l for l in header if l.strip().startswith("#![")]
    crate_docs = [l for l in header if l.strip().startswith("//!")]
    for part in parts:
        lib = f"{D}/{part}/src/lib.rs"
        body = "" if part in missing_parts else read(lib)
        layer_docs = []
        lines = body.splitlines()
        while lines and (lines[0].strip().startswith("//!") or lines[0].strip() == ""):
            layer_docs.append(lines.pop(0))
        while layer_docs and layer_docs[-1].strip() == "":
            layer_docs.pop()
        if part == "core":
            docs = crate_docs + (["//!"] + layer_docs if layer_docs and crate_docs else layer_docs)
        else:
            docs = [f"//! Part of `{pkg}`: {ROLE[part]}."] + (["//!"] + layer_docs if layer_docs else [])
        if not docs:
            docs = [f"//! Part of `{pkg}`: {ROLE[part]}."]
        placed = [it for it in extra_mods if owner_of_module[it.name][0] == part]
        extra = "".join("\n" + "\n".join(it.attrs + [it.text]) + "\n" for it in placed)
        write(lib, "\n".join(inner_attrs + docs) + "\n\n" + "\n".join(lines).strip("\n") + "\n" + extra)

    # Facade lib.rs.
    out = list(inner_attrs)
    modules = [{"core": "`domain`", "inbound": "`inbound`", "outbound": "`outbound`"}[p] for p in parts]
    listed = modules[0] if len(modules) == 1 else ", ".join(modules[:-1]) + " and " + modules[-1]
    noun = "layer" if len(modules) == 1 else "layers"
    header = (
        f"The `{pkg}` family: re-exports its {noun} as {listed}. "
        "Depend on a layer crate directly when you need only one:"
    )
    out.extend(f"//! {line}" for line in textwrap.wrap(header, 76, break_on_hyphens=False))
    for p in parts:
        out.append(f"//! - `{names[p]}`: {ROLE[p]}.")
    out.append("")
    for it in items:
        if it.kind == "mod" and it.name in present:
            part = PART_OF[it.name]
            attrs = it.attrs
            if not any(a.strip().startswith("///") for a in attrs):
                out.append(f"/// {ROLE[part][0].upper() + ROLE[part][1:]} (`{names[part]}`).")
            out += attrs
            out.append(f"pub use {lib_name(names[part])} as {it.name};")
        elif it.kind == "mod" and owner_of_module[it.name][0] != "facade":
            owner = owner_of_module[it.name][0]
            attrs = [a for a in it.attrs if not re.match(r"^\s*#\[cfg\(", a)]
            conds = cfg_text(it.attrs)
            if gates.get(owner):
                conds.append("any(" + ", ".join(f'feature = "{g}"' for g in gates[owner]) + ")")
            if conds:
                attrs.append(f"#[cfg({conds[0] if len(conds) == 1 else 'all(' + ', '.join(conds) + ')'})]")
            vis = re.match(r"^(pub(?:\([^)]*\))?\s+)?", it.text).group(1) or ""
            rest_of_lib = lib_text.replace(it.text, "")
            if not vis and not re.search(rf"(?<![\w:])(self::)?{it.name}::", rest_of_lib):
                out.pop() if out and out[-1] == "" else None
                continue
            out += attrs
            out.append(f"{vis}use {lib_name(names[owner])}::{it.name};")
        else:
            out += it.attrs + ([it.text] if it.text else [])
        out.append("")
    write(f"{src}/lib.rs", "\n".join(out).rstrip("\n") + "\n")

    # 3. Rewrite paths in the layer crates.
    resolver = Resolver(pkg, owner_of_module, root_reexports, facade_items)
    part_files = {}
    for part in parts:
        fs = []
        for dp, _, files in os.walk(os.path.join(ROOT, D, part)):
            for f in files:
                fs.append(os.path.relpath(os.path.join(dp, f), ROOT))
        part_files[part] = sorted(fs)
        for f in part_files[part]:
            if f.endswith(".rs"):
                t = read(f)
                n = resolver.rewrite(part, f, t)
                if n != t:
                    write(f, n)
    facade_files = [f for f in git_files(D) if not any(f.startswith(f"{D}/{p}/") for p in parts)]
    facade_files += [f"{src}/lib.rs"]

    # 4. Manifests.
    write_manifests(D, pkg, manifest, parts, names, gates, part_files, facade_files, config, orig_features)
    insert_members(D, pkg, parts, names)

    # 5. Docs.
    for part in parts:
        write(f"{D}/{part}/AGENTS.md", agents_stub(pkg, part, names, parts))
        link = os.path.join(ROOT, D, part, "CLAUDE.md")
        if not os.path.lexists(link):
            os.symlink("AGENTS.md", link)
    for doc in ("AGENTS.md", "README.md"):
        p = f"{D}/{doc}"
        if os.path.exists(os.path.join(ROOT, p)):
            t = read(p)
            n = t
            for layer in present:
                part = PART_OF[layer]
                n = re.sub(rf"(?<![\w/]){re.escape(f'src/{layer}.rs')}", f"{part}/src/lib.rs", n)
                n = re.sub(rf"(?<![\w/]){re.escape(f'src/{layer}/')}", f"{part}/src/", n)
            for it in extra_mods:
                owner = owner_of_module[it.name][0]
                if owner != "facade":
                    n = re.sub(rf"(?<![\w/])src/{it.name}(\.rs|/)", rf"{owner}/src/{it.name}\1", n)
            if n != t:
                write(p, n)
    if not os.path.lexists(os.path.join(ROOT, D, "CLAUDE.md")) and os.path.exists(os.path.join(ROOT, D, "AGENTS.md")):
        os.symlink("AGENTS.md", os.path.join(ROOT, D, "CLAUDE.md"))

    update_group_guide(D, parts, names)

    # 6. Format.
    libs = [f"{D}/{p}/src/lib.rs" for p in parts] + [f"{src}/lib.rs"]
    try:
        run("rustfmt", "--edition", "2024", *libs)
    except FileNotFoundError:
        raise SystemExit("rustfmt not found: run inside `nix develop`")
    except subprocess.CalledProcessError:
        note("rustfmt failed; the rewritten sources do not parse (see above)")
    run("git", "add", "-u")
    run("git", "add", "-A", D)

    # 7. Fixup.
    if "--no-fixup" not in flags and os.path.exists(patch_path):
        run("git", "apply", "--index", "--whitespace=nowarn", patch_path)
        print(f"applied {os.path.relpath(patch_path, ROOT)}")

    print(f"split {D} into " + ", ".join(names[p] for p in parts) + " and the facade")
    for r in report:
        print("  fixup:", r)
    print("next: cargo x deps, then cargo check the new crates and their callers")


def save_fixup(D, pkg, patch_path):
    # Build the fixed tree with a private index. This captures new files and
    # recognizes snapshot/source renames without staging fixes in the task.
    index = subprocess.check_output(
        ["git", "rev-parse", "--git-path", "index"], cwd=ROOT, text=True,
    ).strip()
    with tempfile.TemporaryDirectory() as temporary:
        private_index = os.path.join(temporary, "index")
        environment = dict(os.environ, GIT_INDEX_FILE=private_index)
        if os.path.isfile(os.path.join(ROOT, index)):
            shutil.copyfile(os.path.join(ROOT, index), private_index)
        else:
            subprocess.run(["git", "read-tree", "--empty"], cwd=ROOT, env=environment, check=True)
        baseline = subprocess.check_output(
            ["git", "write-tree"], cwd=ROOT, env=environment, text=True,
        ).strip()
        excluded = [f":!{g}" for g in GENERATED] + [":!tooling/scripts/crate_moves/hex_splits"]
        tracked = subprocess.check_output(
            ["git", "ls-files", "-z", "--", ".", *excluded], cwd=ROOT, env=environment,
        )
        if tracked:
            subprocess.run(
                ["git", "add", "-u", "--", ".", *excluded],
                cwd=ROOT, env=environment, check=True,
            )
        subprocess.run(
            ["git", "add", "-A", "--", D], cwd=ROOT, env=environment, check=True,
        )
        diff = subprocess.check_output(
            ["git", "diff", "--cached", "--binary", "--find-renames", baseline, "--", ".", *excluded],
            cwd=ROOT, env=environment, text=True,
        )
    if not diff:
        if os.path.exists(patch_path):
            os.remove(patch_path)
        print("no unstaged changes: no fixup")
        return
    os.makedirs(SPLITS, exist_ok=True)
    with open(patch_path, "w") as fh:
        fh.write(diff)
    print(f"wrote {os.path.relpath(patch_path, ROOT)}")


def agents_stub(pkg, part, names, parts):
    deps = "`" + names["core"] + "`" if part != "core" else "nothing in the family"
    users = {
        "core": "the facade and the other layers of the family; crates that need only the models and ports",
        "inbound": f"the `{pkg}` facade and composition roots",
        "outbound": f"the `{pkg}` facade and composition roots",
    }[part]
    return f"""# {names[part]}

## What it is

Part of `{pkg}` (see [the family's AGENTS.md](../AGENTS.md)): {ROLE[part]}.

## Boundaries

- Depends on: {deps}.
- Used by: {users}.

## Checks

- `cargo check -p {names[part]} --all-features --tests`
"""


def update_group_guide(directory, parts, names):
    group = os.path.dirname(directory)
    guide = f"{group}/AGENTS.md"
    if not os.path.isfile(guide):
        return
    text = read(guide)
    family = os.path.basename(directory)
    rows = []
    for part in parts:
        if f"({family}/{part}/AGENTS.md)" not in text:
            rows.append(f"| [`{family}/{part}`]({family}/{part}/AGENTS.md) (package `{names[part]}`) | Part of `{family}`: {ROLE[part]}. |")
    if rows:
        pattern = rf"(?m)^\|.*\]\({re.escape(family)}/AGENTS\.md\).*\|$"
        text = re.sub(pattern, lambda m: m[0] + "\n" + "\n".join(rows), text, count=1)
        write(guide, text)


def write_manifests(D, pkg, manifest, parts, names, gates, part_files, facade_files, config, orig_features):
    return manifests.write_manifests(
        D, pkg, manifest, parts, names, gates, part_files, facade_files, config, orig_features,
        read=read, write=write, note=note, root=ROOT,
    )


def insert_workspace_members(paths):
    """Make implicit path members explicit while preserving root formatting."""
    text = read("Cargo.toml")
    members = tomllib.loads(text)["workspace"]["members"]
    additions = [path for path in paths if path not in members]
    if not additions:
        return
    start = re.search(r"(?m)^members\s*=\s*\[", text)
    if start is None:
        raise SystemExit("root workspace has no members array")
    end = text.find("\n]", start.end())
    if end < 0:
        raise SystemExit("root members must use the repository's multiline format")
    text = text[:end] + "".join(f'\n  "{path}",' for path in additions) + text[end:]
    write("Cargo.toml", text)


def insert_members(D, pkg, parts, names):
    """Register the facade and layers, including implicitly included families."""
    insert_workspace_members([D, *(f"{D}/{part}" for part in sorted(parts))])
    text = read("Cargo.toml")
    match = re.search(rf'^{re.escape(pkg)} = \{{ path = "{re.escape(D)}"[^\n]*\n', text, re.M)
    entries = "".join(f'{names[p]} = {{ path = "{D}/{p}", default-features = false }}\n' for p in sorted(parts))
    if match:
        position = match.end()
    else:
        header = re.search(r"(?m)^\[workspace\.dependencies\]\s*\n", text)
        if header is None:
            raise SystemExit("root workspace has no dependency table")
        position = header.end()
    text = text[:position] + entries + text[position:]
    write("Cargo.toml", text)


if __name__ == "__main__":
    main()
