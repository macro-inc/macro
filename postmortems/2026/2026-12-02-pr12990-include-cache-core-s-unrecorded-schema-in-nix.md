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
source: backfilled
---

# fix(desktop): include cache-core's unrecorded.schema in Nix Rust sources

[#12990](https://github.com/macro-inc/macro/pull/12990), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

`Build Desktop on Tag` has failed in `Build AppImage` on every release tag since `v2026.11.30.0`:

```text
error: couldn't read `.../crates/client/cache-core/src/schema_change/unrecorded.schema`: No such file or directory (os error 2)
   --> crates/client/cache-core/src/schema_change.rs:116:34
```

`cache-core` embeds `schema_change/unrecorded.schema` with `include_bytes!`. The Nix desktop app source is a Crane fileset that keeps only Rust and Cargo files plus an explicit list of other inputs (`extraFileset`), and the file was never added to it. The workspace Rust source in `nix/cloud-storage.nix` has the same gap: its asset filter keeps listed extensions only, so Nix builds of the whole workspace (workspace artifacts, clippy, the nextest archive) cannot compile `cache-core` either. The macOS CEF build already includes all of `crates/` and is unaffected.

## Fix

- `nix/tauri-desktop.nix`: add `unrecorded.schema` to the desktop app's `extraFileset`, by exact path so a rename fails evaluation instead of silently dropping the file again.
- `nix/cloud-storage.nix`: add `.schema` to the workspace asset filter. It is the only `.schema` file in the repository, so no deploy source changes.

No other non-Rust compile-time input of the desktop app or its path dependencies is missing from either fileset.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
