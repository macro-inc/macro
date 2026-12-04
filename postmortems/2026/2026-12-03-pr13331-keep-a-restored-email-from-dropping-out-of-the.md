---
pr: 13331
title: "fix(email): keep a restored email from dropping out of the list again"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.test.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-restore-deletions.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(email): keep a restored email from dropping out of the list again

[#13331](https://github.com/macro-inc/macro/pull/13331), merged 2026-12-03.

## Symptom

Undoing email Trash could briefly restore a row and then hide it again.

## Root cause

The Trash hold could release before the restore prediction was queued. Trash revalidation could also run before restore, and a stale cache read could forward a Trash deletion.

## Fix

Keep each hold until restore enqueue, leave relevant list revalidation to the restore, and decide whether to forward deletions from the recheck's own response. Implement those boundaries in `mailbox-state.ts` and `email-restore-deletions.ts`.

## How it was found

Development wire captures and spans identified all three paths.

## Prevention

Cover restore and revalidation in `mailbox-state.test.ts`, `email-restore-deletions.test.ts`, and `normalized-cache-exchange.test.ts`.

## Prior art

- [#13290](https://github.com/macro-inc/macro/pull/13290): previously preserved an undone thread in Mail lists.
