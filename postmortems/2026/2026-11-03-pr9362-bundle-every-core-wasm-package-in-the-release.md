---
pr: 9362
title: "fix(desktop): bundle every core wasm package in the release build"
date: 2026-11-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(desktop): bundle every core wasm package in the release build

[#9362](https://github.com/macro-inc/macro/pull/9362), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

The desktop release derivation built only the cache and agent-fold wasm packages. Vite left the other loaders' `new URL()` imports unrewritten, so the app served HTML for them and databases, PPTX, DOCX, Figma, PSD, and AI files failed to open on desktop.

## Fix

- `nix/tauri-desktop.nix` builds each core wasm package with the same crate, profile, and SIMD flags as its `just build-*-wasm` recipe, and copies them all in before Vite runs.
- The frontend check fails the build when any package's JS glue or wasm binary is missing from the output.
- `apps/web/AGENTS.md` says new core wasm packages go in `coreWasmPackages`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
