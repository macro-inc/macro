---
pr: 4790
title: "fix(call): surface caller access level so the block badge is correct"
date: 2026-07-14
area: "call"
crates:
  - "call"
  - "models_soup"
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallBlockAdapter.tsx"
  - "apps/web/src/features/block-call/definition.ts"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecord.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordUserAccessLevel.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/call/src/domain/models.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/outbound/pg_call_repo.rs"
  - "crates/models_soup/src/call_record/test.rs"
severity: user-facing
source: enriched
---

# fix(call): surface caller access level so the block badge is correct

[#4790](https://github.com/macro-inc/macro/pull/4790), merged 2026-07-14.

## Symptom

The call header showed VIEWER even for callers who could edit the call.

## Root cause

Call `load()` did not return `userAccessLevel`, so `BlockLoader` used its view fallback.

## Fix

The call service sets `user_access_level` from the existing access receipt when reading a record. `block-call/definition.ts` fetches and primes the call record query, then returns the access level to the block loader. `CallBlockAdapter.tsx` uses `DocumentBlockContainer` for load and error states.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
