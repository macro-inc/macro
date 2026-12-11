---
pr: 838
title: "fix(email): apply an Outlook read change made outside Macro"
date: 2026-12-10
area: "email"
crates:
  - "email_outbound"
  - "outlook_emulator"
paths:
  - ".sqlx/query-62b38dd7fc8764a31c9647c64af56d21cc7b99157c1545cf17eb7362472a8491.json"
  - ".sqlx/query-fe5b19bd429b47709134b74a820a2335f6198885cb4de8ad39a28e2193dd8dd8.json"
  - "crates/email/email/outbound/src/mailbox_pg/ingest.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/organization_rereads.rs"
  - "crates/testing/outlook_emulator/AGENTS.md"
  - "crates/testing/outlook_emulator/src/control.rs"
  - "crates/testing/outlook_emulator/src/mailbox.rs"
  - "crates/testing/outlook_emulator/src/test/sync.rs"
  - "docs/design/outlook-email-support.md"
  - "postmortems/2026/2026-12-10-pr838-apply-an-outlook-read-change-made-outside-macro.md"
severity: user-facing
source: written
---

# fix(email): apply an Outlook read change made outside Macro

[#838](https://github.com/macro-inc/macro-internal/pull/838).

## Symptom

An Outlook email that was opened in another app or on another device stayed
unread in Macro, and one marked unread there stayed read. This had been true
of every Outlook inbox since Outlook sync shipped.

## Root cause

Graph notifies a read-state change, and Macro re-reads the message. The
storage step then skipped any read whose version (the message's ETag) equaled
the stored one, treating the version as proof that nothing changed. Exchange
keeps a message's ETag when only its read state changes, so the re-read
carrying the new state was dropped. The 10-minute catch-up poll ends in the
same skip. The skip already had one exception: folder ancestry can change
trash state without changing the ETag.

## Fix

A read of the stored version is skipped only when the stored organization
matches it too: read state, flag, Inbox, Deleted Items or Junk membership,
Focused or Other, folder and categories. Anything else is written. Its
projection event takes no version dedupe key, because the version's own event
may already be projecting what it read. A read with no changes still writes
nothing.

## How it was found

A user report. On the dev Outlook test inbox, a message marked unread in
Outlook on the web had its re-read queued 0.45 s later by Graph's
notification, but the stored version and read state didn't change.

## Prevention

`mailbox_pg` tests re-read a stored version that carries a new read state,
flag, folder or categories, and failed before the fix. The Outlook emulator
now keeps the change key on an owner's read change, as Exchange does, so the
email end-to-end scenario `outlook_read_state_travels_both_ways` covers this
path. Before, the emulator changed the key on every change and hid the bug.

## Prior art

- [macro-inc/macro#7461](https://github.com/macro-inc/macro/pull/7461): added
  the version skip together with its one exception, for trash state under a
  moved folder. That exception was a per-field patch for a change the version
  doesn't record.
- [macro-inc/macro#14278](https://github.com/macro-inc/macro/pull/14278)
  (`2026-12-06-pr14278-keep-an-outlook-change-made-right-after-macro-s-write-lands.md`):
  an Outlook version that hasn't moved can't tell the owner's change from a
  write that never landed. Don't let the version alone decide.
- [macro-inc/macro#11437](https://github.com/macro-inc/macro/pull/11437)
  (`2026-11-19-pr11437-import-outlook-messages-whose-isread-or-isdraft.md`):
  Graph can return `isRead` as null, which is read as false. The comparison
  uses that normalized state, so it stays consistent.
