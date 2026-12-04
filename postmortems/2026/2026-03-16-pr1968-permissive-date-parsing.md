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
source: backfilled
---

# fix(ai): permissive date parsing

[#1968](https://github.com/macro-inc/macro/pull/1968), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Ai can't figure out what ISO 8601 dates look like so here we are

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
