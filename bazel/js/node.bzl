"""Node for the JS actions: the Nix dev shell's, else the pinned nodejs.org build.

CI's web jobs and developers run Node from the Nix dev shell, which nixpkgs
builds against the system ICU (76.1 for v24.18.0); the nodejs.org binary of the
same version bundles ICU 78.3, which formats some locales differently (pt-PT
12-hour times read "3:15 p.m." instead of "3:15 da tarde", failing
clock-format.test.ts). tooling/bazel-experiment/write-bazelrc-user.sh passes the
shell's binary as --repo_env=JS_NODE; without it, the download is used.
"""

def _node_impl(rctx):
    node = rctx.getenv("JS_NODE")
    if node:
        rctx.symlink(node, "bin/node")
    else:
        rctx.download_and_extract(
            url = rctx.attr.url,
            sha256 = rctx.attr.sha256,
            stripPrefix = rctx.attr.strip_prefix,
        )
    rctx.file("BUILD.bazel", 'exports_files(["bin/node"], visibility = ["//visibility:public"])\n', executable = False)

node = repository_rule(
    implementation = _node_impl,
    attrs = {
        "sha256": attr.string(mandatory = True),
        "strip_prefix": attr.string(mandatory = True),
        "url": attr.string(mandatory = True),
    },
)
