---
pr: 5180
title: "fix desktop Nix builds with cache crates"
date: 2026-07-24
area: "unknown"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix desktop Nix builds with cache crates

[#5180](https://github.com/macro-inc/macro/pull/5180), merged 2026-07-24.

## Symptom

Desktop Nix builds could not resolve the native GraphQL cache crates and their schema input.

## Root cause

The filtered Crane source in `nix/tauri-desktop.nix` was rooted in the nested Tauri workspace, excluding repository-level path dependencies and the schema.

## Fix

Use the repository root as the Cargo source and include the GraphQL schema. Restore the nested lockfile, configure the Tauri target path, and run app build commands from the Tauri directory.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4695](https://github.com/macro-inc/macro/pull/4695): Previously fixed Tauri workspace source selection for plugins.
