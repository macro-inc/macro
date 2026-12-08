---
pr: 4695
title: "fix tauri desktop plugin workspace source"
date: 2026-07-10
area: "unknown"
crates: []
paths:
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix tauri desktop plugin workspace source

[#4695](https://github.com/macro-inc/macro/pull/4695), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

The desktop Nix source hashes still targeted an older plugin workspace source.

## Fix

Point the HTTP and WebSocket Tauri dependencies in `Cargo.toml` at the updated workspace revision. Update both lockfiles and the corresponding source hash in `nix/tauri-desktop.nix`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
