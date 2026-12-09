---
pr: 0
title: "fix(email): keep mail sent to yourself in the inbox"
date: 2026-12-09
area: "email"
crates:
  - "email_db_client"
  - "email_outbound"
  - "email_service"
paths:
  - "crates/email/email/outbound/src/email_pg_repo/test/thread.rs"
  - "crates/email/email/outbound/src/email_pg_repo/thread.rs"
  - "crates/email/email_db_client/src/threads/update.rs"
  - "crates/email/email_db_client/src/threads/update/test.rs"
  - "docs/agent-guide/email.md"
  - "services/email_service/src/pubsub/label_write_sim/world.rs"
severity: user-facing
source: written
---

# fix(email): keep mail sent to yourself in the inbox

[#0](https://github.com/macro-inc/macro/pull/0).

## Symptom

Mail a Gmail user sent from their own address to the same address showed as
Done in Macro and never appeared in the inbox, while other mail clients kept it
in the inbox.

## Root cause

Gmail stores mail sent to yourself as one message labelled both INBOX and SENT.
The thread recompute counted a message toward inbox visibility only when it was
`in_inbox AND NOT in_sent`, a rule from Outlook support (#7461), so a thread
whose only inbox mail was self-sent was hidden on its first recompute (any label
change, such as reading it). The same query's received-mail timestamp, the
thread's `has_received_mail` and unarchive already counted sent mail addressed
to its own sender as received; only the visibility term did not.

## Fix

`recompute_thread_metadata` and `thread_mail_projections_by_ids` count a present
inbox message toward visibility when it is not sent, or when it is sent to its
own sender (addresses compared case-insensitively, as `has_received_mail` and
unarchive do). Trash and Spam still exclude it. The label-write simulation's
expected rule matches. Outlook is unchanged: it files a separate received copy
of mail sent to yourself in Inbox, which was already counted.

## How it was found

A user report.

## Prevention

`email_db_client` tests recompute a self-sent Gmail message (including a
recipient address in another case, and one read through folder facts as IMAP
reads Gmail) and assert the thread stays in the inbox; sent mail to someone
else, and self-sent mail in Trash or Spam, stay out. An `email` outbound test
asserts the mail projection agrees with the recompute for each of those
threads.

## Prior art

- [#8800](https://github.com/macro-inc/macro/pull/8800): added `has_received_mail` with the self-sent exception, but left the visibility term's `NOT in_sent` without it.
- [#12801](https://github.com/macro-inc/macro/pull/12801): changed the same visibility predicate in the recompute, the projection and the label-write simulation together; the rule lives in all three.
- [#7461](https://github.com/macro-inc/macro/pull/7461): Outlook support, where `NOT in_sent` entered the rule.
