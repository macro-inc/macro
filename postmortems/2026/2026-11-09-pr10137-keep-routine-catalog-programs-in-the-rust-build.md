---
pr: 10137
title: "fix(nix): keep routine catalog programs in the Rust build source"
date: 2026-11-09
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): keep routine catalog programs in the Rust build source

[#10137](https://github.com/macro-inc/macro/pull/10137), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

`routine_program` embeds its programs with `include_str!("catalog/*.ts")`, but the Nix source filter in `nix/cloud-storage.nix` still kept only `src/starters/*.ts`. Every Nix build of a service depending on it fails with `couldn't read crates/routine_program/src/catalog/inbox.ts`, so Deploy on Push has failed on main since the catalog change. Cargo-based PR CI doesn't use this filter, so it passed.

## Fix

- Point the filter at `src/catalog/` and rename it `routineCatalogFilter`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
