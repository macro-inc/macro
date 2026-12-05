# agent_fold_wasm

## What it is

The browser build of the agent transcript fold. This crate holds the `cdylib`
and links the [inbound layer's](../agent_fold/inbound/AGENTS.md) wasm-bindgen
exports. Native callers link the fold's layer packages.

Wasm-pack generates the npm package as `agent_fold`. The wrapper stays in
`agent_fold_wasm/`.

## Checks

- `just build-agent-fold-wasm` in `apps/web` (wasm-pack, `--out-name agent_fold`).
