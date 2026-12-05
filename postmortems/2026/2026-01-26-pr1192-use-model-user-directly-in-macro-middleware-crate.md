---
pr: 1192
title: "fix: use model_user directly in macro_middleware crate"
date: 2026-01-26
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/macro_middleware/Cargo.toml"
  - "rust/cloud-storage/macro_middleware/src/cloud_storage/ensure_access/chat.rs"
  - "rust/cloud-storage/macro_middleware/src/cloud_storage/ensure_access/document.rs"
  - "rust/cloud-storage/macro_middleware/src/cloud_storage/ensure_access/project.rs"
severity: user-facing
source: enriched
---

# fix: use model_user directly in macro_middleware crate

[#1192](https://github.com/macro-inc/macro/pull/1192), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

The access middleware in `chat.rs`, `document.rs`, and `project.rs` imported user types through `model`.

## Fix

The `macro_middleware` manifest adds a direct optional `model_user` dependency with its Axum feature. The access middleware imports the user context and extractor directly from that crate.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
