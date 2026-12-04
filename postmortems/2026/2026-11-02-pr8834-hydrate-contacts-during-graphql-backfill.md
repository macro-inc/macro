---
pr: 8834
title: "fix(crm): hydrate contacts during graphql backfill"
date: 2026-11-02
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/queries/soup/backfill-contacts.test.ts"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
severity: user-facing
source: backfilled
---

# fix(crm): hydrate contacts during graphql backfill

[#8834](https://github.com/macro-inc/macro/pull/8834), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

GraphQL cache backfills omitted CRM contacts because contact listings require an explicit filter. Include visible contacts in the auxiliary backfill lane and bump the checkpoint version so previously saved cursors cannot skip them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/backfill-contacts.test.ts`
- `apps/web/src/lib/queries/soup/backfill.test.tsx`

## Prior art

_not recorded_
