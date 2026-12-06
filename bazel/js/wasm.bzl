"""`wasm_pack_pkg`: one wasm-pack package of apps/web, keyed by its content key.

This is the boundary with the Rust side. The action runs the apps/web justfile's
`build-*-wasm` recipe (wasm-pack and cargo from the Nix dev shell, through
the action env's PATH) against the crates in the workspace, and declares only the
package's content key (@wasm_keys) as input instead of the crate closure's files.
The key is the one CI's wasm package cache trusts: it hashes every tracked file
of the closure, its Cargo.lock slice, the toolchain and Nix pins and the
command. So the output is cached exactly as well as CI's cache is, and an edit
that changes no key (a non-closure crate, a test) rebuilds nothing.

Not hermetic: the action reads the source tree outside the sandbox, uses the
dev shell's tools, and keeps cargo's target directories and registry under the
Bazel state directory (`<output_user_root>/..`) so a rebuild after a Rust edit
is incremental, as with `just`. When the Rust side builds wasm32 with
rules_rust, this rule becomes a wasm-bindgen step over its output.
"""

load("//bazel/js:settings.bzl", "JsSettingInfo")
load("//bazel/js:wasm_packages.bzl", "WASM_PACKAGES")

def _resources(_os, _inputs):
    # cargo's own parallelism is capped to match (CARGO_BUILD_JOBS in the script).
    return {"cpu": 8, "memory": 4096}

def _wasm_pack_pkg_impl(ctx):
    pkg = WASM_PACKAGES[ctx.attr.pkg]
    out = ctx.actions.declare_directory(ctx.label.name)
    log = ctx.actions.declare_file(ctx.label.name + ".wasm-pack.log")
    cache = ctx.attr._machine_cache[JsSettingInfo].value
    spec = ctx.actions.declare_file(ctx.label.name + ".wasm-pack.json")
    ctx.actions.write(spec, json.encode_indent({
        "key": ctx.file.key.path,
        "log": log.path,
        "out": out.path,
        "pkg": ctx.attr.pkg,
        "spec": pkg,
    }))
    ctx.actions.run(
        executable = ctx.executable._node,
        arguments = [ctx.file._script.path, spec.path],
        inputs = [ctx.file.key, ctx.file._script, spec],
        outputs = [out, log],
        mnemonic = "WasmPack",
        progress_message = "wasm-pack %s" % ctx.attr.pkg,
        # Reads the workspace's crates by path, so it can't run in a sandbox.
        execution_requirements = {"no-sandbox": "1"},
        resource_set = _resources,
        # The whole default shell environment: cargo builds C dependencies with
        # the dev shell's cc wrapper, whose variables the Rust side's
        # .bazelrc.user passes as action env (wasm_pack.mjs forwards them).
        use_default_shell_env = True,
        env = {"WASM_PKG_CACHE_DIR": cache} if cache else {},
    )
    return [DefaultInfo(files = depset([out]))]

wasm_pack_pkg = rule(
    implementation = _wasm_pack_pkg_impl,
    doc = "Builds one WASM_PACKAGES entry with wasm-pack; the target's name is its output directory.",
    attrs = {
        "key": attr.label(mandatory = True, allow_single_file = True, doc = "@wasm_keys//:<pkg>.key"),
        "pkg": attr.string(mandatory = True, values = sorted(WASM_PACKAGES)),
        "_machine_cache": attr.label(default = "//bazel/js:wasm_machine_cache", providers = [JsSettingInfo]),
        "_node": attr.label(default = "@node//:bin/node", allow_single_file = True, executable = True, cfg = "exec"),
        "_script": attr.label(default = "//bazel/js:wasm_pack.mjs", allow_single_file = True),
    },
)

def wasm_pack_pkgs(name, visibility = None):
    """One wasm_pack_pkg per WASM_PACKAGES entry, named by its directory under
    the package (so its short path is where apps/web imports it from), plus a
    filegroup `name` of all of them."""
    for pkg, spec in WASM_PACKAGES.items():
        wasm_pack_pkg(
            name = spec["out"],
            key = "@wasm_keys//:%s.key" % pkg,
            pkg = pkg,
            visibility = visibility,
        )
    native.filegroup(
        name = name,
        srcs = [spec["out"] for spec in WASM_PACKAGES.values()],
        visibility = visibility,
    )
