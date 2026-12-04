---
pr: 12922
title: "fix(email): keep bulk-trashed rows from flashing back into the inbox"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-mailbox-effects-exchange.ts"
severity: user-facing
source: backfilled
---

# fix(email): keep bulk-trashed rows from flashing back into the inbox

[#12922](https://github.com/macro-inc/macro/pull/12922), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The hold moves to `queries/email/trash-visibility.ts` (`holdEmailTrash`) and now lasts 30 seconds past the commit, the grace feed inserts already give reads issued before them (`FEED_INSERT_GRACE_MS`). A time window covers both kinds of late page whatever the list: a cache-backed Mail list shows its local rows at the commit, so watching what lists show (as the optimistic delete hold does) would end the hold before the stale page lands.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/graphql/items.test.ts`

## Prior art

_not recorded_
