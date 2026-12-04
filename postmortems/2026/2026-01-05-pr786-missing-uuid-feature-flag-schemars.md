---
pr: 786
title: "fix: missing uuid feature flag schemars"
date: 2026-01-05
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.toml"
severity: user-facing
source: backfilled
---

# fix: missing uuid feature flag schemars

[#786](https://github.com/macro-inc/macro/pull/786), merged 2026-01-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

There was some strange workspace dependency resolution going on. When blake and I ran `cargo b` or `cargo c` in `models_search` or `document_storage_service` it would fail due to `JsonSchmea not being implemented for uuid`.

I assume that whatever crates consume `models_search` package have some dependency that adds uuid schemars support. Harmless and safer
to just add feature to workspace.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
