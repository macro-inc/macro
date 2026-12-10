# code_mode_assets

Agent code mode's generated assets: the public SDK and Handlebars bundled for
Deno, the SDK documentation and operation catalogs, every service the SDK can
reach with its host per environment, the TypeScript declarations routine code
is type-checked against, and the SDK kind table (`kinds.json`, from
`packages/sdk-mcp/scripts/kind-table.ts`, read by `crates/ai/code_mode/sdk_catalog`). Built
from `packages/sdk` when this crate compiles; never committed. The generator
is `packages/code-mode-sdk`.

`build.rs` takes the assets from exactly one place:

- `CODE_MODE_ASSETS_DIR` set (Nix builds and Rust CI): that directory, built by
  the `code-mode-assets` flake package from the Nix `node_modules`. Rust CI
  restores it from Namespace's remote cache, keyed by its store path, and
  builds it only on a miss (`steps::code_mode_assets`).
- Unset (local cargo): it runs `packages/code-mode-sdk/scripts/generate.ts`
  with `bun` into `OUT_DIR`, rerunning when SDK, generator or lockfile sources
  change.

## Checks

- `cargo build -p code_mode_assets` after `bun install --frozen-lockfile` at the
  repository root and in `packages/sdk`.
- `nix build --no-link .#code-mode-assets` after changing the generator's inputs
  or `nix/cloud-storage.nix`.

## Gotchas

- A failed run or a missing file fails the build; there is no stale fallback.
- A new generator input outside `GENERATOR_INPUTS` in `build.rs` or the
  `codeModeAssetsSrc` filter in `nix/cloud-storage.nix` leaves cargo or Nix
  builds stale; add it to both.
- Compiling this crate (and every dependent, including DSS and the agent
  harness) needs bun and both `node_modules` installs unless
  `CODE_MODE_ASSETS_DIR` is set.
