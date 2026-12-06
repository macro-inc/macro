---
pr: 1819
title: "fix the dss build"
date: 2026-03-06
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix the dss build

[#1819](https://github.com/macro-inc/macro/pull/1819), merged 2026-03-06.

## Symptom

The document storage service failed to build.

## Root cause

The build exceeded the crate's Rust recursion limit.

## Fix

Set `recursion_limit` to `256` in `document_storage_service/src/main.rs`. This permits deeper compiler expansion for that crate.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
