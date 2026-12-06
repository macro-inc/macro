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

<!-- sections below are filled in as the work lands -->
