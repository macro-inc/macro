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
source: enriched
---

# fix(desktop): bundle every core wasm package in the release build

[#9362](https://github.com/macro-inc/macro/pull/9362), merged 2026-11-03.

## Symptom

Desktop release builds could fail to open databases and several document types because a loader received HTML instead of its Wasm module.

## Root cause

The Nix frontend build prepared only cache and agent-fold Wasm assets before Vite resolved loader URLs.

## Fix

In `nix/tauri-desktop.nix`, `coreWasmPackages` builds and copies the full package list before Vite runs. The frontend build rejects output missing the corresponding glue or binary.

## How it was found

_not recorded_

## Prevention

The desktop Nix frontend output check requires JS glue and Wasm for each listed package.

## Prior art

- [#8374](https://github.com/macro-inc/macro/pull/8374): Added the agent-fold artifacts that were previously handled individually.
