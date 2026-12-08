---
pr: 12224
title: "fix(deploy): build deps-only artifacts with the real vendored crates"
date: 2026-11-25
area: "deploy"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(deploy): build deps-only artifacts with the real vendored crates

[#12224](https://github.com/macro-inc/macro/pull/12224), merged 2026-11-25.

## Symptom

Deploy on Push failed warming the release and Lambda dependencies with a missing `sqlx_postgres::Postgres` type.

## Root cause

Crane's dependency-only source stubs path crates, including the vendored PostgreSQL implementation. `sqlx-macros-core` needs that crate's real types during dependency compilation.

## Fix

`nix/cloud-storage.nix` derives the vendor patch paths from the root Cargo manifest and includes their real sources in dependency-only builds. Both deployment artifact paths get the vendored implementation.

## How it was found

Both warm-dependencies jobs reported compiler error E0425 in `sqlx-macros-core`.

## Prevention

No new regression test added.

## Prior art

None found.
