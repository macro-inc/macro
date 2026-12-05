---
pr: 8374
title: "fix(desktop): include agent fold wasm in release bundles"
date: 2026-10-20
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): include agent fold wasm in release bundles

[#8374](https://github.com/macro-inc/macro/pull/8374), merged 2026-10-20.

## Symptom

Agent sessions failed to load in the macOS desktop release.

## Root cause

`nix/tauri-desktop.nix` prepared the GraphQL cache WASM but omitted agent-fold glue and WASM. The unresolved worker import received HTML for the missing module.

## Fix

The desktop Nix build generates the agent-fold package and copies it into the frontend before Vite runs. It checks that both generated assets are present in the output.

## How it was found

Building without agent-fold reproduced the worker hash from the failed release.

## Prevention

`nix/tauri-desktop.nix` rejects desktop frontend bundles missing the agent-fold glue or WASM.

## Prior art

None found.
