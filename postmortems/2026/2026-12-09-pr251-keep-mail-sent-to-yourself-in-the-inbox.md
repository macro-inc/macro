---
pr: 251
title: "fix(email): keep mail sent to yourself in the inbox"
date: 2026-12-09
area: "email"
crates:
  - "email_db_client"
  - "email_outbound"
  - "email_service"
paths:
  - ".sqlx/query-27b2a7f3c4f6f6c5b02946cd7685385c20cac629c1ba3e39bb952c5d52c7f141.json"
  - ".sqlx/query-3ddbf7933ae0519cb791993b283d173cd9b3fdf364c9fec47e31371ec1615b5d.json"
  - ".sqlx/query-6c2a2fb68a7f59294b4f04d2c49a5ce975829dbfac607a139899429f2668418e.json"
  - ".sqlx/query-f347e0a99ace010b528479fcda1e2a67bf6ee6940bf862f1a8ae87265de58043.json"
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

[#251](https://github.com/macro-inc/macro-internal/pull/251).

## Symptom

Mail a Gmail user sent from their own address to the same address showed as
Done in Macro and never appeared in the inbox, while other mail clients kept it
in the inbox.

## Root cause

Gmail stores mail sent to yourself as one message labelled both INBOX and SENT.
The thread recompute counted a message toward inbox visibility only when it was
`in_inbox AND NOT in_sent`, a rule from macro-inc/macro#1270 that Outlook support (macro-inc/macro#7461)
carried into SQL, so a thread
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

- [macro-inc/macro#8800](https://github.com/macro-inc/macro/pull/8800): added `has_received_mail` with the self-sent exception, but left the visibility term's `NOT in_sent` without it.
- [macro-inc/macro#12801](https://github.com/macro-inc/macro/pull/12801): changed the same visibility predicate in the recompute, the projection and the label-write simulation together; the rule lives in all three.
- [macro-inc/macro#1270](https://github.com/macro-inc/macro/pull/1270): made a thread visible only through a non-sent message with INBOX, which first hid mail sent to yourself.
- [macro-inc/macro#7461](https://github.com/macro-inc/macro/pull/7461): Outlook support, which moved that rule into the SQL recompute as `NOT in_sent`.
