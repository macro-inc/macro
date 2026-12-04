---
pr: 11444
title: "fix(email): settle an Outlook import read Graph answers 404 at once"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-1d46a4c3429d6c40f61d3ccc1ae9da8bb64f15277bde285bdae47f8938011f26.json"
  - ".sqlx/query-3f4c4e1d828cb1af2f9ad0545ef57b3994e2366bd33693144ce518613398fb74.json"
  - ".sqlx/query-60ad2c9a7c037e1ffd3261cb01eba13c2f5b24ae6b8dabda8bce3dabe183fef3.json"
  - ".sqlx/query-6f8cf44e825a9d63b59ca194d9273877528b65f8b64e9384893a2597a511e70e.json"
  - ".sqlx/query-af08cfc74901a7b7d3ca21e0289db1b3508cd98dc19668c5cf9efda2c85bb9fd.json"
  - ".sqlx/query-d50e0b7495228d881bba1744e44a94b460df55bace5c9e4eafab19fed46fc63e.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_resolution.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/settings.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "docs/design/outlook-email-support.md"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): settle an Outlook import read Graph answers 404 at once

[#11444](https://github.com/macro-inc/macro/pull/11444), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

On a test Outlook mailbox, Graph's Deleted Items delta lists entries that `GET /me/messages/{id}` answers 404 for, every time: 27 of the 341 items the folder's `totalItemCount` reports. The reconcile read each 404 as a location that had not settled, read again 30 s and 60 s later, then settled the row as `absent`. `absent` had nothing to mark, because nothing was ever stored. Import completion waits for every import row, so each import of that mailbox ended about 90 s after its last real message, and every new import round lists the entries again. Other mailboxes show the same deferrals (`location_unsettled` on import reconciles).

The entries are most likely not mail. Graph's messages API does not serve deleted calendar items, contacts or tasks, yet the folder's count includes them. This is not confirmed: their item class has not been read.

## Fix

```
before  import row: read 404 -30 s- read 404 -60 s- read 404 -> absent -> import completes
after   import row: read 404 -> absent -> import completes
        live row:   read 404 -30 s- read 404 -60 s- read 404 -> absent   (unchanged)
```

Retrying a 404 covers a read that follows a change Graph's message read can briefly miss: a change notification, or a command Macro just sent. That is live work. An import row comes from an import round's listing of a folder, or it rechecks a message Macro already stored (after an expired delta cursor, or a re-import). Either way the message existed before the read. A 404 there means the message has left the mailbox, or the entry is one Graph lists but never serves as a message. A retry only gives the same answer later.

For that to hold, a live change that lands on a queued import row has to make the row live. Folder pages (`is_import AND EXCLUDED.is_import`) and mailbox commands (`is_import = false`) already did that. The draft, draft-resolution, draft-transfer, settings and folder-catalog enqueues kept the flag, so a folder moved into Trash during a re-import, for example, would have left its messages' rechecks as import work. They now clear it on conflict too.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
