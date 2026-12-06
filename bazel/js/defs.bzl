"""`js_run`: run one JS tool over declared sources, keyed by the @npm stamp.

The action's inputs are the sources (copied into a private work tree by
bazel/js/runner.mjs), the @npm stamp and links, Node, Bun and the runner. The
installed node_modules is read by path and not hashed per file: the stamp
changes whenever anything the install reads changes.
"""

load(":settings.bzl", "JsSettingInfo")

# Bazel's local scheduler reserves this many CPUs for an action (the tool's own
# worker count should match). resource_set takes a top-level function.
def _cpu1(_os, _n):
    return {"cpu": 1}

def _cpu4(_os, _n):
    return {"cpu": 4}

def _cpu8(_os, _n):
    return {"cpu": 8}

def _cpu16(_os, _n):
    return {"cpu": 16}

_RESOURCES = {1: _cpu1, 4: _cpu4, 8: _cpu8, 16: _cpu16}

def _short_path(f):
    return f.short_path

def _pair(f):
    # External files (the npm stamp, Node, Bun) are not part of the work tree.
    if f.short_path.startswith("../"):
        return []
    return [f.path, f.short_path]

def _action_path(ctx):
    # Only PATH from --action_env (the dev shell's Nix store PATH, which tests
    # spawn bash, just and coreutils from), plus //bazel/js:extra_path. Not the
    # whole default shell environment: the Rust side's toolchain variables
    # there would change these actions' keys without changing what they do.
    path = ctx.configuration.default_shell_env.get("PATH", "")
    extra = ctx.attr._extra_path[JsSettingInfo].value
    return ":".join([p for p in [path, extra] if p])

JsResultInfo = provider(
    doc = "A js_run action's log and, for record_status, its exit-code file.",
    fields = ["log", "status"],
)

def _js_run_impl(ctx):
    name = ctx.label.name
    log = ctx.actions.declare_file(name + ".log")
    # A sibling of the outputs, not an output itself; the runner removes it.
    work = log.path[:-len(".log")] + ".work"

    outputs = [log]
    out_pairs = []
    status = None
    if ctx.attr.record_status:
        if ctx.attr.out_dir or ctx.attr.out_files:
            fail("record_status keeps a failed run's result, so it takes no outputs besides the log")
        status = ctx.actions.declare_file(name + ".status")
        outputs.append(status)
    if ctx.attr.out_dir:
        out = ctx.actions.declare_directory(name)
        outputs.append(out)
        out_pairs.append([ctx.attr.out_dir, out.path])
    for rel, out_name in ctx.attr.out_files.items():
        out = ctx.actions.declare_file(out_name)
        outputs.append(out)
        out_pairs.append([rel, out.path])

    srcs = depset(transitive = [s.files for s in ctx.attr.srcs])
    inputs_list = ctx.actions.declare_file(name + ".inputs")
    listing = ctx.actions.args()
    listing.set_param_file_format("multiline")
    # Sorted: the manifest is an input, and a depset's order follows which
    # packages own the files, so moving a file to another package (a crate's
    # new BUILD file) would change its bytes, and every action's key.
    listing.add_all(sorted(srcs.to_list(), key = _short_path), map_each = _pair)
    ctx.actions.write(inputs_list, listing)

    spec = ctx.actions.declare_file(name + ".spec.json")
    fields = {
        "argv": ctx.attr.argv,
        "bun": ctx.file._bun.path,
        "cwd": ctx.attr.cwd,
        "env": ctx.attr.env,
        "inputs": inputs_list.path,
        "keep_work": False,
        "log": log.path,
        "mnemonic": ctx.attr.mnemonic,
        "node": ctx.executable._node.path,
        "npm_links": ctx.file._npm_links.path,
        "npm_stamp": ctx.file._npm_stamp.path,
        "outputs": out_pairs,
        "work": work,
    }
    if status:
        fields["status"] = status.path
    ctx.actions.write(spec, json.encode_indent(fields))

    ctx.actions.run(
        executable = ctx.executable._node,
        arguments = [ctx.file._runner.path, spec.path],
        inputs = depset(
            [ctx.file._runner, spec, inputs_list, ctx.file._npm_stamp, ctx.file._npm_links, ctx.file._bun],
            transitive = [srcs],
        ),
        outputs = outputs,
        mnemonic = ctx.attr.mnemonic,
        progress_message = "%s %%{label}" % ctx.attr.mnemonic,
        execution_requirements = {tag: "1" for tag in ctx.attr.execution_tags},
        resource_set = _RESOURCES[ctx.attr.cpus],
        env = {"PATH": _action_path(ctx)},
    )
    if status:
        return [DefaultInfo(files = depset([log, status])), JsResultInfo(log = log, status = status)]
    return [DefaultInfo(files = depset(outputs[1:] or [log])), JsResultInfo(log = log, status = None)]

js_run = rule(
    implementation = _js_run_impl,
    doc = "Runs `argv` in a work tree of `srcs` with the @npm install linked in.",
    attrs = {
        "argv": attr.string_list(mandatory = True, doc = "Command; {work}, {npm}, {node}, {bun} and {state} (the Bazel state directory, for tool caches that outlive the action) are substituted."),
        "cpus": attr.int(default = 1, values = [1, 4, 8, 16], doc = "CPUs Bazel reserves for the action."),
        "cwd": attr.string(mandatory = True, doc = "Working directory, relative to the work tree root."),
        "env": attr.string_dict(doc = "Extra environment, with the same substitutions."),
        "execution_tags": attr.string_list(),
        "mnemonic": attr.string(default = "JsRun"),
        "out_dir": attr.string(doc = "A directory the tool writes (work-tree relative), output as <name>/."),
        "out_files": attr.string_dict(doc = "Work-tree relative file -> output file name."),
        "record_status": attr.bool(doc = "Record the tool's exit code as <name>.status and succeed: for tests, whose failures are cached results that js_check_test reports, not build errors. No outputs besides the log."),
        "srcs": attr.label_list(allow_files = True),
        "_bun": attr.label(default = "@bun_linux_x64//:bun", allow_single_file = True),
        "_extra_path": attr.label(default = "//bazel/js:extra_path", providers = [JsSettingInfo]),
        "_node": attr.label(default = "@node//:bin/node", allow_single_file = True, executable = True, cfg = "exec"),
        "_npm_links": attr.label(default = "@npm//:links.json", allow_single_file = True),
        "_npm_stamp": attr.label(default = "@npm//:stamp", allow_single_file = True),
        "_runner": attr.label(default = "//bazel/js:runner.mjs", allow_single_file = True),
    },
)

def _js_check_test_impl(ctx):
    # A check's action fails the build when the tool fails, so its test passes
    # once the log exists. A record_status action (Vitest) always succeeds and
    # this test exits with the tool's code. Either way the expensive work is a
    # cached build action and `bazel test` only reads its result.
    result = ctx.attr.result[JsResultInfo]
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    files = [result.log]
    lines = [
        "#!/bin/sh",
        "log='%s'" % result.log.short_path,
        "# Vitest's failed files, then the end of the log (its summary).",
        "grep -E '^ +FAIL ' \"$log\" | sort -u",
        "tail -n 40 \"$log\"",
    ]
    if result.status:
        files.append(result.status)
        lines.append("exit \"$(cat '%s')\"" % result.status.short_path)
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = script, runfiles = ctx.runfiles(files = files))]

js_check_test = rule(
    implementation = _js_check_test_impl,
    doc = "A test that reports a js_run target's result: its log, and its exit code for record_status.",
    attrs = {"result": attr.label(mandatory = True, providers = [JsResultInfo])},
    test = True,
)

def _rlocation(f):
    return f.short_path[3:] if f.short_path.startswith("../") else "_main/" + f.short_path

def _js_dev_server_impl(ctx):
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    wasm = [d for d in ctx.files.wasm if d.is_directory]
    lines = [
        "#!/usr/bin/env bash",
        "# Generated by js_dev_server (bazel/js/defs.bzl).",
        "set -euo pipefail",
        'runfiles="${RUNFILES_DIR:-$0.runfiles}"; runfiles="$(\\cd "$runfiles" && pwd)"',
        'ws="${BUILD_WORKSPACE_DIRECTORY:?run this with bazel run}"',
        'node="$runfiles/%s"' % _rlocation(ctx.executable._node),
        'bun="$runfiles/%s"' % _rlocation(ctx.file._bun),
        "# The wasm packages Bazel built, into the gitignored directories the app",
        "# imports them from (what `bun run dev:prepare` writes).",
        "sync() {",
        '  local from="$runfiles/$1" to="$ws/$2"',
        '  if ! diff -rq "$from" "$to" >/dev/null 2>&1; then',
        '    echo "js_dev_server: updating $2" >&2',
        '    rm -rf "$to"; mkdir -p "$(dirname "$to")"; cp -rL "$from" "$to"; chmod -R u+w "$to"',
        "  fi",
        "}",
    ]
    for d in wasm:
        lines.append("sync %s %s" % (_rlocation(d), d.short_path))
    lines += [
        "# The dev server runs in the workspace, on its live sources (HMR), with",
        "# the workspace's own install.",
        'if [ ! -e "$ws/node_modules/vite/bin/vite.js" ]; then',
        '  (\\cd "$ws" && "$bun" install --frozen-lockfile)',
        "fi",
        '\\cd "$ws/%s"' % ctx.attr.cwd,
        'export PATH="$(dirname "$node"):$PATH"',
        'exec "$node" "$ws/node_modules/vite/bin/vite.js" %s "$@"' % " ".join(["'%s'" % a for a in ctx.attr.vite_args]),
    ]
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    runfiles = ctx.runfiles(files = wasm + [ctx.executable._node, ctx.file._bun])
    return [DefaultInfo(executable = script, runfiles = runfiles)]

js_dev_server = rule(
    implementation = _js_dev_server_impl,
    doc = "`bazel run` target: the Vite dev server in the workspace, with Bazel-built wasm packages and pinned Node.",
    attrs = {
        "vite_args": attr.string_list(doc = "Arguments to vite, before the caller's."),
        "cwd": attr.string(mandatory = True),
        "wasm": attr.label_list(doc = "wasm_pack_pkg targets, synced into the workspace by short path."),
        "_bun": attr.label(default = "@bun_linux_x64//:bun", allow_single_file = True),
        "_node": attr.label(default = "@node//:bin/node", allow_single_file = True, executable = True, cfg = "exec"),
    },
    executable = True,
)
