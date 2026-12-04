---
pr: 4935
title: "fix(tags): add label menu"
date: 2026-07-16
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/TagPicker.tsx"
  - "apps/web/src/features/property/tags/useDocTags.ts"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: backfilled
---

# fix(tags): add label menu

[#4935](https://github.com/macro-inc/macro/pull/4935), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the context-menu to tag-picker handoff so Add label opens reliably.

Persists a staged tag selection through one query-layer mutation with one optimistic soup update, parallel idempotent option deltas, and per-delta rollback on partial failure.

Verification:
- `bun check`
- targeted Biome check
- browser: picker handoff 10/10; row updated while two requests were blocked; injected partial failure preserved the successful label
- `bun run test`: 1,738 passed; 12 unrelated failures require `Promise.withResolvers` in the local runtime

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
