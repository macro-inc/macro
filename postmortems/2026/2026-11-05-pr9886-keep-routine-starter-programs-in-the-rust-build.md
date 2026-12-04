---
pr: 9886
title: "fix(nix): keep routine starter programs in the Rust build source"
date: 2026-11-05
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): keep routine starter programs in the Rust build source

[#9886](https://github.com/macro-inc/macro/pull/9886), merged 2026-11-05.

## Symptom

Nix deploy builds depending on `routine_program` failed because the compiler could not read `src/starters/inbox.ts`.

## Root cause

The cloud-storage Nix source filter removed TypeScript files even though the Rust crate embedded those starter programs with `include_str!`.

## Fix

`nix/cloud-storage.nix` adds a filter for TypeScript files under `crates/routine_program/src/starters/`. The build receives the embedded inputs without bringing in unrelated web sources.

## How it was found

Service deploy builds reported the missing starter path.

## Prevention

No new regression test added.

## Prior art

None found.
