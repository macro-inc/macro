---
pr: 412
title: "fix(email): read notified Outlook mail while other folders import"
date: 2026-12-09
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-57e30c88bb27b4f2596a72ff9c05f710be8af5b8d48b374e6df8d4c476c37614.json"
  - ".sqlx/query-c0a0a83bc95a222051d01feb4224a4bbe0ed65f364f20bc4b5466cbc71f2b67e.json"
  - ".sqlx/query-ffd0cd89955c1cd0807258c9491d715c3525890d260fa1e95064293ee8f852e3.json"
  - "crates/email/email/core/src/mailbox.rs"
  - "crates/email/email/core/src/mailbox/live_pass.rs"
  - "crates/email/email/core/src/mailbox/live_pass/test.rs"
  - "crates/email/email/core/src/mailbox/test.rs"
  - "crates/email/email/core/src/mailbox/watches.rs"
  - "crates/email/email/core/src/message_source/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/notified_reads.rs"
  - "crates/email/email/outbound/src/mailbox_pg/watches.rs"
  - "crates/email/email/outbound/src/mailbox_pg/watches/test.rs"
  - "docs/runbooks/outlook-sync.md"
  - "postmortems/2026/2026-12-09-pr412-read-notified-outlook-mail-while-other-folders.md"
severity: user-facing
source: written
---

# fix(email): read notified Outlook mail while other folders import

[#412](https://github.com/macro-inc/macro-internal/pull/412).

## Symptom

New mail in an Outlook mailbox that was still importing older folders reached Macro 10 to 80 minutes after it arrived, although the mailbox's subscription delivered every notification within a second.

## Root cause

`queue_notified_message` queued no read for a mailbox with any folder still in its import round, so a live read of old, unimported mail would not raise a new-mail notification. The import live pass stores new mail only for a folder that is itself importing. The Inbox imports first, so once it finished while a large folder such as Sent kept importing, its new mail had neither fast path and waited for the Inbox poll: ten minutes after the last one, then behind every other mailbox's polls in the shared folder line. No earlier guarantee broke; the finished-folder-in-an-importing-mailbox case was never covered.

## Fix

Notified reads are queued while the mailbox imports. The read itself decides: a message not stored yet, in a folder still in its import round, and received before that round's live pass window is stored as import work, as the round would store it, with no new-mail notification. Everything else is stored as new mail. The decision applies to every live read, because a notification can promote a row the round already queued.

## How it was found

Traces of a mailbox with late mail: every notification was accepted but queued no read, and the Inbox's new mail came from a poll about 34 minutes late, while only another folder was still importing.

## Prevention

`new_mail_in_a_finished_folder_is_stored_on_the_next_message_read_while_another_folder_imports` fails without the change. Two more tests pin the boundary: old mail named during its folder's import is stored as import work, and new mail in an importing folder is stored as new mail. The notify span now counts skipped reads (`outlook.messages_skipped`) and the reconcile span records `outlook.read_as_import`.

## Prior art

- macro-inc/macro#11689 (`2026-11-20-pr11689-read-the-message-an-outlook-notification-names.md`): added notified reads and the import-round condition this PR removes.
- macro-inc/macro#11366 (`2026-11-19-pr11366-store-new-outlook-mail-while-its-folder-imports.md`): the live pass, which covers only a folder that is itself importing.
- macro-inc/macro#12061 (`2026-11-24-pr12061-import-outlook-inbox-first-and-log-refused.md`): imports the Inbox first, which makes a finished Inbox beside an importing folder the common case.
- macro-inc/macro#12099, macro-inc/macro#12818 (`2026-12-01-pr12818-poll-when-every-outlook-import-round-a-turn.md`): give polls a share of claims beside import rounds; the poll line itself still runs late (tracked separately).
- macro-inc/macro#12843 (`2026-12-01-pr12843-show-new-outlook-mail-without-waiting-behind-its.md`): projects new mail ahead of import messages, once stored.
