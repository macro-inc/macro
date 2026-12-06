---
pr: 1403
title: "fix: replace dss query keys"
date: 2026-02-08
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/utils.ts"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/macro-entity/src/queries/rename.ts"
  - "js/app/packages/queries/email/draft.ts"
severity: user-facing
source: enriched
---

# fix: replace dss query keys

[#1403](https://github.com/macro-inc/macro/pull/1403), merged 2026-02-08.

## Symptom

_not recorded_

## Root cause

Email and rename mutations targeted the legacy `queryKeys.all.dss` prefix for list cache operations.

## Fix

Use `soupKeys.items._def` for list query operations in `next-soup/utils.ts`, email compose and draft code, and the entity DSS and rename helpers. The mutations now target the list's current query-key prefix.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
