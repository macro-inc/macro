"""Content keys for the wasm-pack packages, as a repository rule.

Each key is apps/web/scripts/wasm-cache-key.ts's hash of what the package's
wasm32 build reads (its crate closure's tracked files, the toolchain and Nix
pins, `.cargo`, `static_assets`, its Cargo.lock slice, the root manifest and
the build command), so it equals the key CI's wasm package cache uses.

A wasm build action declares only its key file as input and reads the crates
from the workspace (bazel/js/wasm.bzl). Bazel re-runs this rule when a watched
file changes; an edit that leaves a key unchanged rebuilds nothing.
"""

load("//bazel/js:wasm_packages.bzl", "WASM_PACKAGES", "recipe_command")

def _wasm_keys_impl(rctx):
    root = rctx.workspace_root
    closures = json.decode(rctx.read(root.get_child(".github/workspace-dep-closures.json"), watch = "yes"))
    wasm_closures = closures["wasm_closures"]

    dirs = {"nix": True, ".cargo": True, "static_assets": True}
    for pkg in WASM_PACKAGES:
        if pkg not in wasm_closures:
            fail("wasm_keys: no wasm closure for %s in .github/workspace-dep-closures.json" % pkg)
        for d in wasm_closures[pkg]:
            dirs[d] = True
    for d in sorted(dirs):
        rctx.watch_tree(root.get_child(d))
    for f in ["Cargo.lock", "Cargo.toml", "rust-toolchain.toml", "flake.lock", "flake.nix", "apps/web/scripts/wasm-cache-key.ts"]:
        rctx.watch(root.get_child(f))

    web = str(root.get_child("apps/web"))
    commands = {pkg: recipe_command(pkg, web) for pkg in WASM_PACKAGES}
    script = rctx.path(Label("//bazel/js:wasm_keys.ts"))
    result = rctx.execute([rctx.path(rctx.attr.bun), script, str(root), json.encode(commands)], quiet = True)
    if result.return_code != 0:
        fail("wasm_keys failed:\n%s\n%s" % (result.stdout, result.stderr))

    keys = ["%s.key" % pkg for pkg in sorted(WASM_PACKAGES)]
    rctx.file("BUILD.bazel", "exports_files(%s, visibility = [\"//visibility:public\"])\n" % json.encode(keys), executable = False)

wasm_keys = repository_rule(
    implementation = _wasm_keys_impl,
    attrs = {
        "bun": attr.label(allow_single_file = True, mandatory = True),
    },
)
