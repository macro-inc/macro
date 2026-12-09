---
pr: 4763
title: "fix wasm-pack cache home for nix builds"
date: 2026-07-13
area: "unknown"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix wasm-pack cache home for nix builds

[#4763](https://github.com/macro-inc/macro/pull/4763), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

The desktop Nix build did not override the cache locations used by the WebAssembly build tools.

## Fix

`nix/tauri-desktop.nix` points `HOME` and `XDG_CACHE_HOME` into the build's temporary directory in `preBuild`. This gives the build a writable cache location.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
