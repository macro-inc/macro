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
source: backfilled
---

# fix(desktop): include agent fold wasm in release bundles

[#8374](https://github.com/macro-inc/macro/pull/8374), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Agent sessions fail to load in the macOS desktop app because its Nix release build supplies only the GraphQL cache WASM package. Vite leaves the missing agent-fold glue import unchanged, and Tauri serves HTML for that absent JavaScript module. Building without the package reproduces the reported `fold.worker-CHNdhdrd.js` hash exactly.

## Fix

- Build the agent-fold JavaScript glue and WASM as a Nix dependency and copy them into the frontend source before Vite runs.
- Reject desktop frontend bundles that omit either generated asset.
- Document that desktop Nix releases bypass the normal `just build-wasm` recipes.

The full Nix frontend build passes. Its emitted worker and WASM successfully fold all 15 transcript fixtures under `tauri://` in WebKitGTK; macOS WKWebView verification remains pending.

Original task: https://macro.com/app/task/01a154b3-c06b-7b9a-9a68-e8d27681e418

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
