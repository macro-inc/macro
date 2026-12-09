---
pr: 445
title: "fix(email): poll Outlook folders by role, not on every notification"
date: 2026-12-09
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-08831e4602f029ff328f13c142bb76ec54710a12ae17a0bd46cd8c759ce77ec2.json"
  - ".sqlx/query-8fcb2c52e6e164502260ff581e090e8f4413c3a504315cee4db4ac047dc95eea.json"
  - "crates/email/email/core/src/mailbox.rs"
  - "crates/email/email/core/src/mailbox/schedule.rs"
  - "crates/email/email/core/src/mailbox/schedule/test.rs"
  - "crates/email/email/core/src/mailbox/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg.rs"
  - "crates/email/email/outbound/src/mailbox_pg/catalog.rs"
  - "crates/email/email/outbound/src/mailbox_pg/claims.rs"
  - "crates/email/email/outbound/src/mailbox_pg/commands/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/drafts/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/reimport/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/settle/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/crm_cleanup.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/imap.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/imap_startup.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/label_gains.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/lock_timeouts.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/notified_reads.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/poll_schedule.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/projection_retries.rs"
  - "crates/email/email/outbound/src/mailbox_pg/test/retries.rs"
  - "crates/email/email/outbound/src/mailbox_pg/watches.rs"
  - "crates/email/email/outbound/src/mailbox_pg/watches/test.rs"
  - "docs/runbooks/outlook-sync.md"
  - "postmortems/2026/2026-12-09-pr445-poll-outlook-folders-by-role-not-on-every.md"
severity: user-facing
source: written
---

# fix(email): poll Outlook folders by role, not on every notification

[#445](https://github.com/macro-inc/macro-internal/pull/445).

## Symptom

Outlook folder polls, the backup check for mail a notification missed, ran 30 to 70 minutes past their schedule. Over 24 hours, `longest_due` polls waited a median of about 36 minutes after they came due. A mailbox whose notifications or notified reads failed got its new mail that late.

## Root cause

Demand for polls was several times what the sync loops serve. Every finished folder was re-polled 10 minutes after its last poll, whatever its role. Most folders are ones the owner made, so the schedule asked for about 122k polls an hour against about 20k served. Each change notification also made every folder of its mailbox due, even when the message it named was queued for a direct read, so one notification in a mailbox with thousands of folders added thousands of polls. Earlier fixes moved the interval from 2 to 10 minutes and reordered the line's claims. Both left demand above what the loops serve.

## Fix

Poll intervals depend on the folder's role. The Inbox keeps 10 minutes, system folders get 1 hour and user folders 6 hours. Without a subscription they get 2 minutes, 30 minutes and 4 hours, which keeps even a loss of every subscription under what the loops serve. That brings today's demand to about 6.6k polls an hour. A notification whose message read is queued wakes no folder. A read that finds its message in a folder the catalog lacks makes the catalog due itself. Claim spans now time the window query that picks their rows, and a slow empty window gets a span of its own, to show where a loop's time goes.

## How it was found

`@outlook.due_ms` on enumerate spans showed the line's wait. Replica counts gave the folders per role and the polls served per hour, and comparing the two showed the schedule's demand was above capacity.

## Prevention

`a_subscribed_mailbox_polls_each_kind_of_folder_on_its_own_interval` and `a_notification_whose_message_is_queued_wakes_no_folder` fail without the change. `a_notification_that_queues_no_read_wakes_the_folders` and the extended unsynced-read test pin the cases that still wake. The PR body records the demand arithmetic, including the worst case without subscriptions, so a later interval change can be checked against capacity.

## Prior art

- macro-inc/macro#12075: moved subscribed mailboxes from 2 to 10 minutes. It changed only the constant, and demand stayed above capacity.
- macro-inc/macro#12099, macro-inc/macro#12818 (`2026-12-01-pr12818-poll-when-every-outlook-import-round-a-turn.md`): changed the order of claims on the same line. A claim order cannot fix demand above capacity.
- macro-inc/macro#11653 (`2026-11-20-pr11653-stop-large-outlook-imports-stalling-behind-folder.md`): a notification keeps a due stream's place. It still woke every folder.
- macro-inc/macro#11689 (`2026-11-20-pr11689-read-the-message-an-outlook-notification-names.md`): notified reads, which make the all-folder wake redundant once a read is queued.
- macro-internal#412 (`2026-12-09-pr412-read-notified-outlook-mail-while-other-folders.md`): queues notified reads while folders import and records this line as tracked separately.
