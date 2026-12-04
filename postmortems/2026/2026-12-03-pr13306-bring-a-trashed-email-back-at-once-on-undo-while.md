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
source: backfilled
---

# fix(email): bring a trashed email back at once on Undo while Mail catches up

[#13306](https://github.com/macro-inc/macro/pull/13306), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Undo of an email Trash sometimes took 3 to 9 seconds to bring the email back, and when it did, the list cursor landed on another row. Before a Trash, the app keeps each thread's Mail fields (`EmailTrashRestoreFields`) so Undo can predict the row back at once. It read them from the on-device cache with a 250 ms budget. The cache engine runs one request at a time, writes before reads, and in the seconds after Mail opens it is writing the first Mail pages, each taking seconds. A Trash in that window queued its read behind those writes and missed the budget. Undo then had nothing to predict from, and the row came back only when the server answered the restore.

## Fix

- **Rows a Mail list renders** (`shownRecord(key)`, next to `holds(key)` on the active Soup query registration in `queries/soup/graphql/active-queries.ts`). A flat Mail list (an input with an `emailView`) returns the record it renders for a row: the row's entity must be in what the list renders after its Done and delete projection, and the record comes from its own `data()` or feed inserts. A row a pending Done hides keeps its old Inbox state in the page data, so it is not handed over. It keeps no copy and adds no store. Other lists, grouped lists and disabled lists return nothing.
- **Restore point** (`queries/email/mailbox-state.ts`). Each batch of a Trash takes the restore fields of every thread a mounted Mail list shows from that record. It does this before its hold hides the rows (the hold removes them from the list's `data()`). It reads from the cache only the threads no list shows, for example an email open full-pane with no list, with the same 250 ms budget as before. When every thread is shown, there is no read and the Trash is sent at once. A row missing any restore field counts as not shown, and `RESTORE_FIELDS` is checked at compile time against the Mail list's row type, so a field dropped from that selection fails the build rather than quietly sending every Trash through the cache read. List previews have no `__typename`, so the restore point writes it. The prediction Undo sends is otherwise built the same way as from the cache read.
- **Span** (`email.trash.restore_point`). It now records `email.restore_point.from_list` and `email.restore_point.from_cache` beside `kept` and `late`; `late` is false when nothing was read.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/mailbox-state.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`

## Prior art

_not recorded_
