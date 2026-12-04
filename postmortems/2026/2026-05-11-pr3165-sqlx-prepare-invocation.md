---
pr: 3165
title: "Fix sqlx prepare invocation"
date: 2026-05-11
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/sqlx.just"
severity: user-facing
source: enriched
---

# Fix sqlx prepare invocation

[#3165](https://github.com/macro-inc/macro/pull/3165), merged 2026-05-11.

## Symptom

The database prepare recipe failed when it tried to prepare the workspace SQLx metadata.

## Root cause

`rust/cloud-storage/sqlx.just` invoked `sqlx prepare` directly for a Cargo workspace operation.

## Fix

The recipe now invokes `cargo sqlx prepare --workspace`. It still passes the feature and test flags through to Cargo.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
