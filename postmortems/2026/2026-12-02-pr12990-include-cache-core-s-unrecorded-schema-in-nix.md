---
pr: 12990
title: "fix(desktop): include cache-core's unrecorded.schema in Nix Rust sources"
date: 2026-12-02
area: "desktop"
crates:
  - "cache-core"
  - "client"
paths:
  - "crates/client/cache-core/AGENTS.md"
  - "nix/cloud-storage.nix"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): include cache-core's unrecorded.schema in Nix Rust sources

[#12990](https://github.com/macro-inc/macro/pull/12990), merged 2026-12-02.

## Symptom

The release AppImage build failed to compile `cache-core` because `unrecorded.schema` was missing.

## Root cause

`include_bytes!` embedded a non-Rust input omitted by both the desktop Crane fileset and the workspace asset filter.

## Fix

Include `schema_change/unrecorded.schema` through the filters in `nix/tauri-desktop.nix` and `nix/cloud-storage.nix`. Document the requirement for embedded inputs in `crates/client/cache-core/AGENTS.md`.

## How it was found

The PR body records the missing file compiler diagnostic in Build AppImage on release tags.

## Prevention

No new regression test added.

## Prior art

None found.
