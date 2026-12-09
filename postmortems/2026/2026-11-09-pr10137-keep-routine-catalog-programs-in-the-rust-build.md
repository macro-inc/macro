---
pr: 10137
title: "fix(nix): keep routine catalog programs in the Rust build source"
date: 2026-11-09
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): keep routine catalog programs in the Rust build source

[#10137](https://github.com/macro-inc/macro/pull/10137), merged 2026-11-09.

## Symptom

Nix builds of services depending on `routine_program` failed because embedded TypeScript programs were missing.

## Root cause

The Rust crate's `include_str!` paths moved to `src/catalog`, while `nix/cloud-storage.nix` still retained TypeScript under `src/starters`.

## Fix

The source filter now includes the catalog directory. It is renamed `routineCatalogFilter` to match the embedded inputs.

## How it was found

The PR records a missing-source error in Nix builds.

## Prevention

No new regression test added.

## Prior art

None found.
