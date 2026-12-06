"""`bun install --frozen-lockfile` of the Bun workspace, as a repository rule.

The repository holds what the install wrote: `node_modules`, each workspace's
nested `node_modules`, and copies of the manifests it read. It also writes:

- `stamp`: a hash of everything the install reads (bun.lock, bunfig.toml, every
  workspace manifest, the patches, Bun's version and the install flags). With a
  frozen lockfile and no lifecycle scripts the install is a function of these,
  so actions are keyed by the stamp instead of node_modules' 186k files.
- `links.json`: the node_modules directories and the links in them that point
  at workspace packages. An action rebuilds those links into its own copy of
  the sources (bazel/js/runner.mjs); every other entry links here.

The repository is reproducible, so Bazel's repo contents cache can share one
install between worktrees with the same inputs.
"""

_INSTALL_FLAGS = [
    "--frozen-lockfile",
    # The Nix node_modules derivation installs without lifecycle scripts too.
    "--ignore-scripts",
    "--linker=hoisted",
    # Bun's Linux default, as a developer's install runs. copyfile (block
    # clones) stalled on ZFS: a clone of a cache file extracted moments earlier
    # waits for the transaction group to sync (zfs_bclone_wait_dirty=1), which
    # took 1-3 minutes per group on the loaded host. Nothing writes into the
    # repository's node_modules: actions link to it read-only.
    "--backend=hardlink",
    "--no-progress",
    "--no-summary",
]

def _read_workspace_file(rctx, rel):
    return rctx.read(rctx.workspace_root.get_child(rel), watch = "yes")

def _bun_install_impl(rctx):
    bun = rctx.path(rctx.attr.bun)
    manifest = json.decode(_read_workspace_file(rctx, "package.json"))

    workspaces = manifest["workspaces"]
    if type(workspaces) == "dict":
        workspaces = workspaces["packages"]
    for ws in workspaces:
        if "*" in ws:
            fail("bun_install: workspace globs are not supported: " + ws)

    inputs = ["package.json", "bun.lock", "bunfig.toml"]
    inputs += [ws + "/package.json" for ws in workspaces]
    inputs += sorted(manifest.get("patchedDependencies", {}).values())
    for rel in inputs:
        rctx.file(rel, _read_workspace_file(rctx, rel), executable = False, legacy_utf8 = False)

    env = {
        # Keep the user's global bunfig out of the install.
        "HOME": str(rctx.path(".home")),
        "BUN_INSTALL_CACHE_DIR": rctx.getenv("BUN_INSTALL_CACHE_DIR") or str(rctx.path(".bun-cache")),
        "NO_COLOR": "1",
    }
    rctx.report_progress("bun install (%d workspaces)" % len(workspaces))
    result = rctx.execute([bun, "install"] + _INSTALL_FLAGS, environment = env, timeout = 3600, quiet = False)
    if result.return_code != 0:
        fail("bun install failed (%d):\n%s\n%s" % (result.return_code, result.stdout, result.stderr))

    version = rctx.execute([bun, "--version"]).stdout.strip()
    finalize = rctx.path(Label("//bazel/js:npm_finalize.mjs"))
    result = rctx.execute(
        [bun, finalize, ".", version, " ".join(_INSTALL_FLAGS), json.encode(workspaces)] + inputs,
        environment = env,
    )
    if result.return_code != 0:
        fail("npm_finalize failed:\n%s\n%s" % (result.stdout, result.stderr))
    rctx.delete(".home")
    rctx.delete(".bun-cache")

    rctx.file("REPO.bazel", 'ignore_directories(["**/node_modules"])\n', executable = False)
    rctx.file("BUILD.bazel", 'exports_files(["stamp", "links.json"], visibility = ["//visibility:public"])\n', executable = False)
    return rctx.repo_metadata(reproducible = True)

bun_install = repository_rule(
    implementation = _bun_install_impl,
    attrs = {
        "bun": attr.label(allow_single_file = True, mandatory = True),
    },
)
