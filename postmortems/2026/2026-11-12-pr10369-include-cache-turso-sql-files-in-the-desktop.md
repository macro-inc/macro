---
pr: 10369
title: "fix(nix): include cache-turso SQL files in the desktop build's source fileset"
date: 2026-11-12
area: "nix"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(nix): include cache-turso SQL files in the desktop build's source fileset

[#10369](https://github.com/macro-inc/macro/pull/10369), merged 2026-11-12.

## Symptom

The desktop Nix build could not read the embedded contact search SQL file.

## Root cause

The filtered desktop source excluded SQL under `crates/client/cache-turso/src`, though the Rust module embedded it with `include_str!`.

## Fix

In `nix/tauri-desktop.nix`, the desktop extra fileset includes SQL files under the cache storage source. Embedded queries are therefore available during compilation.

## How it was found

The desktop Linux build lane reported the missing file.

## Prevention

No new regression test added.

## Prior art

None found.
