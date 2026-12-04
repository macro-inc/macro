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
source: enriched
---

# fix(crm): hydrate contacts during graphql backfill

[#8834](https://github.com/macro-inc/macro/pull/8834), merged 2026-11-02.

## Symptom

CRM contacts were missing from GraphQL cache backfills.

## Root cause

In `lib/queries/soup/backfill.ts`, the auxiliary lane did not send the explicit contact filter required by the listing endpoint.

## Fix

Include visible CRM contacts in the auxiliary filter. Bump the checkpoint version so persisted cursors do not skip the new input.

## How it was found

_not recorded_

## Prevention

Add `backfill-contacts.test.ts` and update `backfill.test.tsx` for the new filter and checkpoints.

## Prior art

- [#4988](https://github.com/macro-inc/macro/pull/4988): Introduced separate item-type backfill lanes.
