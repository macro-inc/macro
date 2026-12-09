---
pr: 356
title: "fix(email): bring mail sent to yourself back to the inbox after Not spam or Restore"
date: 2026-12-09
area: "email"
crates:
  - "email_core"
  - "email_outbound"
paths:
  - ".sqlx/query-2e15f4ac9f0400e221e6a705a53a82c78d26d1a393edb7385ef424bd198b46cc.json"
  - ".sqlx/query-f70cff549dc0ae2f807de10ea59dc56c40487b2285bf56aa0e1f4cd743e31fe7.json"
  - "crates/email/email/core/src/message_labels/test.rs"
  - "crates/email/email/core/src/models/mailbox_action.rs"
  - "crates/email/email/outbound/src/email_pg_repo/mailbox_action.rs"
  - "crates/email/email/outbound/src/email_pg_repo/test/folders.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): bring mail sent to yourself back to the inbox after Not spam or Restore

[#356](https://github.com/macro-inc/macro-internal/pull/356).

## Symptom

In a Gmail inbox, Not spam or Restore on a thread of mail the user sent to their
own address took it out of Spam or Trash into Archived instead of the inbox.
Gmail's own buttons move the conversation back to the inbox.

## Root cause

A Gmail folder move decides its label writes in `GmailFolderMove::label_writes`,
which wrote INBOX back only when received mail (`!is_sent`) had been in the
folder. That choice came from macro-inc/macro#13702, when sent mail never
counted toward the inbox. #251 made mail sent to its own sender count, but the
folder move kept the received-only rule, so such a thread lost INBOX on the way
into Spam or Trash and never got it back.

## Fix

The thread's mailbox facts carry a `sent_to_self` flag: sent mail with a
recipient whose address matches the sender's, case-insensitively, the rule #251's
recompute uses. A move out of Spam or Trash writes INBOX back when mail that was
in the folder is received or sent to yourself. A thread mixing that with sent
mail to others goes back whole, as at Gmail; a thread of only sent mail to others
still just leaves the folder. Outlook and IMAP had no gap: their restores move
every non-draft message to the Inbox.

## How it was found

The dev check of #251: Not spam on a thread of mail sent to yourself left it in
Archived.

## Prevention

An `email_core` test runs the folder move over mail sent to yourself, a mixed
thread, sent mail to others, a draft, and mail never in the folder, for Spam and
Trash. Two `email` outbound tests take a thread of mail sent to yourself into
Trash and Spam and back through the service, and assert the INBOX write and the
thread back in the inbox. All three fail without the fix.

## Prior art

- [macro-inc/macro#13702](https://github.com/macro-inc/macro/pull/13702): made the folder move's label writes and kept sent mail, "even addressed to themselves", out of the inbox on a restore.
- [macro-inc/macro#12917](https://github.com/macro-inc/macro/pull/12917): Restore from Trash had to write INBOX back for received mail, because Gmail drops INBOX as TRASH is added.
- [macro-inc/macro#11283](https://github.com/macro-inc/macro/pull/11283): Not spam first changed only SPAM and left the thread archived; the fix added the INBOX write for received mail.
- [#251](https://github.com/macro-inc/macro-internal/pull/251): counted mail sent to yourself toward inbox visibility; the folder move was the one place still restoring received mail only.
