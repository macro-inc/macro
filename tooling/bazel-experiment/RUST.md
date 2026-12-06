# The Rust workspace under Bazel

Part of the Bazel experiment: the Cargo workspace (422 members, 1744 locked
third-party crates) built, tested and linted by Bazel 9 with rules_rust 0.75 and
crate_universe, next to the cargo build it does not replace. Nothing here is
wired into `just`, CI or deploys.

## Running it

Always go through the launcher, which pins Bazel (bazelisk from the repo's
nixpkgs) and writes the untracked `.bazelrc.user`:

```sh
tooling/bazel-experiment/bazel build //:local_stack_bins           # every run_local service binary
tooling/bazel-experiment/assemble_local_stack.sh <dir>             # ...laid out for --binaries-dir
just run_local --no-doppler --binaries-dir <dir> --instance <name> # boot the stack on them
tooling/bazel-experiment/bazel test //crates/macro_user_id/...     # tests (test feature profile)
tooling/bazel-experiment/bazel build --config=clippy //crates/...  # clippy
```

All Bazel state (output root, disk cache, repository cache, bazelisk) lives
under `~/.local/state/bazel-experiment/`; the disk cache is shared by every
worktree. No `nix develop` is needed: the launcher evaluates the dev shell once
per flake input change (`nix print-dev-env`, cached and GC-pinned) and hands
its toolchain environment to Bazel.

## Layout

| Path | What |
| --- | --- |
| `MODULE.bazel`, `.bazelrc`, `.bazelversion`, `REPO.bazel`, `BUILD.bazel` | Root module and flags (machine-neutral). |
| `tooling/bazel-experiment/bazel`, `bazelrc_user.py` | Launcher; writes `.bazelrc.user` (state paths, Nix toolchain env). |
| `bazel/rust/gen_build.py` | BUILD generator (checked in with its output). |
| `bazel/rust/crates.MODULE.bazel`, `cargo-bazel-lock.json` | crate_universe over `Cargo.lock` (generated / pinned). |
| `bazel/rust/annotations.MODULE.bazel` | Hand-written per-crate overrides (Cargo profile overrides). |
| `bazel/rust/defs.bzl`, `sqlx_cargo.sh`, `BUILD.bazel` | Feature-profile flag, shared rustc env, sqlx offline shim. |
| `bazel/rust/root_files.bzl` | Generated: root-owned files crates read, `.sqlx` groups, `//:local_stack_bins`. |
| `<member>/BUILD.bazel` (422) | Generated. |
| `tooling/bazel-experiment/assemble_local_stack.sh` | Build + lay out the `--binaries-dir`. |

## Regenerating BUILD files

```sh
nix develop -c python3 bazel/rust/gen_build.py           # or --check
```

Rerun after any `Cargo.toml`/`Cargo.lock` change, a new crate, a new
`include_str!`-style read outside a crate, or a new `.sqlx` query. Cost: about
1–1.5 minutes on solaris (four `cargo tree`/`metadata` resolutions, ~40 s, plus
a scan of every tracked `.rs`/`.sql` file, ~35 s, I/O bound). After a manifest
change crate_universe also re-splices on the next build
(`CARGO_BAZEL_REPIN=1 tooling/bazel-experiment/bazel build ...`): about 7
minutes for this workspace on a loaded machine.

### Repinning third-party crates

`bazel/rust/cargo-bazel-lock.json` pins crate_universe's splice of `Cargo.lock`.
crate_universe records `[patch.crates-io]` path crates (`vendor/*`) with absolute
paths, which would tie the lockfile to one checkout. After a repin, make it
portable again:

```sh
CARGO_BAZEL_REPIN=1 tooling/bazel-experiment/bazel query @crates//:all >/dev/null
python3 bazel/rust/portable_lock.py
```

`portable_lock.py` rewrites the paths relative to the workspace and recomputes
the lockfile's checksum (it asks crate_universe for the digest it expects).
`bazel/rust/rules_rust_relative_paths.patch` (a `single_version_override` in
`MODULE.bazel`) makes crate_universe resolve a relative path against the root
module. Upstreaming that patch would remove both pieces.

## How the Cargo build is mirrored

| Cargo | Bazel |
| --- | --- |
| `Cargo.lock`, 1744 crates | crate_universe `from_cargo` over the same lock and every member manifest; `Cargo.lock` is never rewritten. Hub repo `@crates`. |
| `[patch.crates-io]` → `vendor/` | Spliced by crate_universe as path crates (`local_crate_mirror`), see above. |
| workspace-hack (hakari) | Dropped: crate_universe resolves third-party features once for the whole workspace, which is what hakari approximates. |
| 422 members | One generated `BUILD.bazel` per member (`rust_library`/`rust_proc_macro` `:lib`, one `rust_binary` per bin, `cargo_build_script`, `rust_test`). |
| Feature resolution | Per feature profile, from `cargo tree` (below). |
| `[profile.dev]` + dev shell `CARGO_PROFILE_DEV_DEBUG=line-tables-only` | `--compilation_mode=fastbuild` (opt-level 0, debug assertions) plus `-Cdebuginfo=line-tables-only`. |
| `[profile.dev.package.turso_*] opt-level = 2` | `crate.annotation(rustc_flags = ["-Copt-level=2"])` in `annotations.MODULE.bazel`. |
| mold (dev shell RUSTFLAGS) | `-Clink-arg=-fuse-ld=mold` for target and exec rustc. |
| Toolchain 1.94.0 (`rust-toolchain.toml`) | `rust.toolchain(versions = ["1.94.0"], edition = "2024")`: rules_rust's downloaded rustc/clippy. |
| Nix dev shell (gcc wrapper, cmake, pkg-config, openssl, `NIX_*`) | `.bazelrc.user` hands the dev shell's toolchain variables to build scripts (`--action_env`), repository rules (`--repo_env`) and rustc (`extra_rustc_env`). |
| `SQLX_OFFLINE=true` + `.sqlx` caches | Same; see sqlx below. |
| `CARGO_PKG_*`, `CARGO_MANIFEST_DIR`, `CARGO_BIN_EXE_*` | Set by rules_rust or the generator. `CARGO_PKG_AUTHORS` is left out: no crate reads it, and it would copy contact details into BUILD files. |

### Feature profiles

Cargo resolves features per invocation; Bazel builds one configuration. The
generator runs `cargo tree` three times and emits `select()`s on
`//bazel/rust:profile`:

- `local` (default): `cargo tree -e normal,build -p <each run_local package>
  --features <inventory.rs local_features>`, i.e. exactly `just run_local`'s one
  `cargo build`. 350 of 422 members are in that closure; the rest are
  `target_compatible_with` incompatible in this profile, so `//...` patterns skip
  them.
- `workspace`: `cargo build --workspace`.
- `test` (set by `bazel test` in `.bazelrc`): `cargo test --workspace`, with
  dev-dependencies. `rust_test` targets are incompatible outside it.

First-party features match cargo's exactly in each profile. Third-party crates
have one resolution (crate_universe's, over the whole workspace with default
features). Against the `local` build that adds features to 18 of the 957
third-party crates in the closure and removes none (measured with
`cargo tree -f '{p}|{f}'` against the lockfile): `arc_lock` on
parking_lot/lock_api, `wasm_js` on getrandom, `wasm-bindgen` on time, `alloc` on
the icu4x crates, `ansi-parsing`/`unicode-width` on console, serde support in
opentelemetry-proto, `time` on tracing-subscriber, `collections` on bumpalo,
`graphmap` on petgraph 0.6. All additive and inert on Linux.

The profile flag is part of the top-level configuration, so it does not change
the output directory (`bazel-out/k8-fastbuild` for all three): switching between
`bazel build` and `bazel test` reruns only the first-party crates whose features
differ, and third-party crates are shared. It does discard Bazel's in-memory
analysis cache (73k configured targets), costing a re-analysis.

### Build scripts

12 first-party build scripts run as `cargo_build_script` with cargo's
environment (`use_default_shell_env`, the dev shell's toolchain variables).
Files a script reads outside its package are declared by the generator:
`include_str!`-style reads are found by scanning sources, and the rest are
listed by hand in `BUILD_SCRIPT_DATA`/`COMPILE_DATA` in `gen_build.py`
(migrations for `macro_db_migrator`, `packages/starter-agent` for `agent_git`,
the SDK and code-mode sources for `code_mode_assets`). Two scripts were changed
to stop assuming they run from the crate directory (commit 52af7dfe5e4):
`agent_git` (`include_str!` relative to `CARGO_MANIFEST_DIR`) and
`universal_input` (reads `CARGO_MANIFEST_DIR` at run time).

`code_mode_assets` runs `bun packages/code-mode-sdk/scripts/generate.ts`
(TypeDoc over the TypeScript SDK). Bun resolves the symlinked sandbox inputs
back to the checkout and reads the checkout's `node_modules` from there, so
`node_modules` is an undeclared input (`bun.lock` stands in for it in the
action key). With a JS toolchain under Bazel this should take the SDK from
the JS side's output instead.

Third-party build scripts (aws-lc-sys and rdkafka-sys via cmake, openssl-sys via
pkg-config, ring, the protobuf crates) build unchanged with the dev shell's
environment; none needed an annotation.

### sqlx offline

Query macros read `.sqlx/query-<hash>.json` from `CARGO_MANIFEST_DIR/.sqlx`,
then from the workspace root, which they find with `$CARGO metadata`. Every
first-party rustc action gets `SQLX_OFFLINE=true` and `CARGO` pointing at
`bazel/rust/sqlx_cargo.sh`, which answers with the execution root
(`SQLX_BAZEL_ROOT=${pwd}`, substituted by rules_rust's process wrapper, so no
absolute path enters the action key). The generator hashes every string literal
and `.sql` file of a crate and gives the crate only the root `.sqlx` files it
uses (`//:sqlx_<crate>`, 131 groups), so preparing one query recompiles only the
crates that contain it. The two per-crate caches (`crates/teams/.sqlx`,
`crates/chat/.sqlx`) are package files and globbed.

## Sandboxing and what is loosened

Everything runs sandboxed, with these loosenings:

1. **processwrapper-sandbox, not linux-sandbox.** Bazel probes linux-sandbox by
   running `/bin/true` inside it; NixOS has no `/bin/true`, the probe fails and
   Bazel silently falls back to the symlink-forest sandbox: no mount, network
   or `/tmp` isolation, so undeclared absolute-path reads go unnoticed. The
   linux-sandbox binary itself works on this host. The fix is a `/bin/true` on
   the host (a NixOS config change, out of scope here) or a Bazel patch to
   probe with another binary.
2. **`--@rules_rust//cargo/settings:use_default_shell_env=True`.** Build
   scripts see the action environment (the dev shell's toolchain variables), as
   cargo's do. The variables are fixed by `.bazelrc.user`, not the caller's
   shell (`--incompatible_strict_action_env`).
3. **`code_mode_assets` reads the checkout's `node_modules`** (above).
4. **Repository rules use the host's `git`** for crate_universe's git
   dependencies; the dev shell has none. It affects fetching only, not action
   keys.

Nothing is tagged `no-sandbox`, `no-remote` or `local`.

## Remote-cache readiness

Action keys hold no absolute paths, user names or timestamps:

- The machine-specific state paths live only in startup/common flags
  (`.bazelrc.user`), which are not action inputs.
- Every value handed to actions from the dev shell is a `/nix/store` path,
  identical on any machine with this `flake.lock`; the dev shell's per-worktree
  `-rpath <worktree>/outputs/out/lib` is dropped and its derivation-specific
  `-frandom-seed=<hash>` replaced by a constant. `bazelrc_user.py` fails if a
  worktree path survives.
- The crate_universe lockfile has no absolute paths (above).
- sqlx gets the execution root through `${pwd}`.

What still limits sharing beyond this machine:

- The `/nix/store` paths are inputs: cache hits need the same `flake.lock`, and
  remote *execution* needs workers with the same store paths (or a Nix-built
  toolchain image). A Bazel-native C toolchain and hermetic sysroot would remove
  that.
- The binaries' RUNPATH and dynamic linker are Nix store paths (that is what
  run_local's containers expect: they mount `/nix/store`).
- `code_mode_assets`' undeclared `node_modules`, and the processwrapper
  sandbox's blindness to undeclared reads.

The disk cache is shared by every worktree (`~/.local/state/bazel-experiment/disk-cache`).

## NixOS workarounds

- Bazel itself: bazelisk from the repository's nixpkgs (`nix build --inputs-from
  . nixpkgs#bazelisk`); the Bazel binary it downloads and rules_rust's
  downloaded rustc run through nix-ld.
- C toolchain: rules_cc's autodetected toolchain with `CC` = the dev shell's gcc
  wrapper, whose `NIX_*` variables are passed to every action that links.
- The dev shell's environment is evaluated once per flake input hash with
  `nix print-dev-env` and GC-pinned as a profile under the state directory, so
  the store paths the cache keys name can't be collected.
- Host `git` for repository rules; `/bin/true` (sandbox, above).

<!-- tests, clippy and numbers below -->
