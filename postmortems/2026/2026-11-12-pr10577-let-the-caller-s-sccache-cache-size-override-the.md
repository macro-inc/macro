---
pr: 10577
title: "fix(nix): let the caller's SCCACHE_CACHE_SIZE override the devshell default"
date: 2026-11-12
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): let the caller's SCCACHE_CACHE_SIZE override the devshell default

[#10577](https://github.com/macro-inc/macro/pull/10577), merged 2026-11-12.

## Symptom

The Nix development shell forced a 30 GB sccache even when the caller supplied a larger size.

## Root cause

The dev shell's `SCCACHE_CACHE_SIZE` attribute overrode the inherited value when Nix exported it.

## Fix

Default the variable within `shellHook` in `nix/cloud-storage.nix`. Preserve a value already set by the caller and use 30 GB when it is missing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
