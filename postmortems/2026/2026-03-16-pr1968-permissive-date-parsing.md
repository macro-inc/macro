---
pr: 1968
title: "fix(ai): permissive date parsing"
date: 2026-03-16
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/ai_tools/Cargo.toml"
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/ai_tools/src/read.rs"
  - "rust/cloud-storage/ai_tools/src/serde_utils.rs"
severity: user-facing
source: enriched
---

# fix(ai): permissive date parsing

[#1968](https://github.com/macro-inc/macro/pull/1968), merged 2026-03-16.

## Symptom

The AI read-thread tool could reject a channel transcript request containing a date the model supplied outside the expected format.

## Root cause

The `ReadThread.messages_since` field used the standard Chrono deserializer for an optional local datetime.

## Fix

Apply `deserialize_permissive_datetime_opt` from `ai_tools/src/serde_utils.rs` and store the date in UTC. The parser accepts multiple common formats, and missing or empty values remain optional.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
