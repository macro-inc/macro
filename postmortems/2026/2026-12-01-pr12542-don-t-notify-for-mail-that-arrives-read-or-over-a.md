---
pr: 12542
title: "fix(email): don't notify for mail that arrives read or over a week old"
date: 2026-12-01
area: "email"
crates:
  - "docs"
  - "email"
paths:
  - "apps/docs/product/email.mdx"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message/notifications.rs"
  - "crates/email/src/domain/mailbox/new_mail.rs"
  - "crates/email/src/domain/mailbox/new_mail/test.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/projection/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): don't notify for mail that arrives read or over a week old

[#12542](https://github.com/macro-inc/macro/pull/12542), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Every message that is new to Macro's database raised a new-email notification, whatever its date or read state. When someone imported a year of old, mostly read mail into a connected Outlook mailbox, the Inbox's live sync stored each imported message as new mail and Macro notified for every one: about 1,200 notifications in two hours, and Home filled with months-old mail.

Production counts over a week (a 1-in-8 sample of new-email notifications) show the same flood from three sources, all through the live path:

- provider-side imports into a connected mailbox, like the one above;
- a Gmail inbox's first sync: one inbox connected that week raised about 12,000 notifications for mail months to years old in its first 8 hours;
- Outlook import rounds for newly created folders, one of which raised about 2,000 notifications for mail up to 6 years old.

About 16,600 notifications that week were for mail dated 7 or more days before it reached Macro, 98% of them in bursts from fewer than 25 inboxes.

## Fix

One rule, `notifies_as_new_mail` in `crates/email/src/domain/mailbox/new_mail.rs`, decides whether a stored message counts as new mail: it is still unread when Macro decides, and it is dated no more than 7 days before Macro stored it. Gmail's `filter_notifiable_message` and Outlook's `should_notify` both ask it, after their own checks (sent, drafts, imports, folders, Macro's own senders).

Both providers date mail by when they received it, so mail can only look old on arrival when it was imported or moved in from elsewhere, or when Macro synced it late. In the same week's sample, the late-sync catch-ups (after a reconnect or during a long first import) were all under 7 days old, so they still notify.

Re-measured with this exact rule, it skips:

- 152 of the 153 sampled notifications of the import above (148 for their age);
- 1,559 of the 1,562 sampled notifications of the Gmail first-sync floods;
- 275 of the 286 sampled notifications of the Outlook import-round floods, leaving the unread mail from the last few days.

Ordinary mail is barely affected: 0.1% of it is dated more than 7 days back, and 3% (Gmail) to 13% (Outlook) was already read in another app before Macro stored it, which no longer notifies.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
