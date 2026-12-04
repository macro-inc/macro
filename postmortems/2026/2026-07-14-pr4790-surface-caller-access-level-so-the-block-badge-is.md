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
source: backfilled
---

# fix(call): surface caller access level so the block badge is correct

[#4790](https://github.com/macro-inc/macro/pull/4790), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The call block never returned `userAccessLevel` from `load()`, so `BlockLoader` fell back to `'view'` and the header permission badge always rendered "VIEWER" — even for channel members with edit access (the real edit gate is enforced server-side, so editing worked; only the badge was wrong).

Backend: add `user_access_level` to the `CallRecord` read response, resolved from the access receipt the view extractor already mints (no extra query).

Frontend: bring the call block in line with every other block instead of the earlier component-side workaround — `load()` fetches the record, primes its query (no duplicate fetch), and returns `userAccessLevel`, so `BlockLoader` wires the badge. The component wraps `DocumentBlockContainer`, so loading / unauthorized / not-found now render through the framework, dropping the bespoke `Switch` and the ad-hoc permission effect.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
