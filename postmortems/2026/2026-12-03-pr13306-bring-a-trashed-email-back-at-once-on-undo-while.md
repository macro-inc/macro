---
pr: 13306
title: "fix(email): bring a trashed email back at once on Undo while Mail catches up"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
severity: user-facing
source: enriched
---

# fix(email): bring a trashed email back at once on Undo while Mail catches up

[#13306](https://github.com/macro-inc/macro/pull/13306), merged 2026-12-03.

## Symptom

Undoing Trash could take several seconds to restore a message and move the selection to another row.

## Root cause

The pre-trash snapshot read competed with cache writes under a 250 ms budget. A missed read left undo without the fields needed to predict the restored row.

## Fix

Read currently rendered entries through `shownRecord` before hiding them. Use the cache only for threads no active Mail list shows and predict the restored row from the captured fields.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/email/mailbox-state.test.ts` and `soup/graphql/items.test.ts` cover restore snapshots and rendered row access.

## Prior art

- [#8247](https://github.com/macro-inc/macro/pull/8247): It addressed Mail list stability during Undo and other updates.
