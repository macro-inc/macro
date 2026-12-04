---
pr: 13301
title: "fix(email): keep a reply to a message still being sent in its thread"
date: 2026-12-03
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_e2e"
  - "email_service"
  - "gmail_emulator"
paths:
  - ".sqlx/query-ca1aa24d0ac0ef84762b211be1978bd5a050c14350c803abd44c6799de1450c6.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/scheduled_delivery.rs"
  - "crates/email/src/domain/scheduled_delivery/parent.rs"
  - "crates/email/src/domain/scheduled_delivery/parent/test.rs"
  - "crates/email/src/domain/scheduled_delivery/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/scheduled.rs"
  - "crates/email_db_client/src/messages/scheduled/delivery.rs"
  - "crates/email_e2e/tests/send_delivery.rs"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/state.rs"
  - "crates/gmail_emulator/src/test/mail.rs"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outbound/scheduled_delivery.rs"
  - "services/email_service/src/pubsub/scheduled/worker.rs"
  - "services/email_service/src/util/gmail/send.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep a reply to a message still being sent in its thread

[#13301](https://github.com/macro-inc/macro/pull/13301), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A reply to your own Gmail message, sent while that message is still in its undo window or still being delivered, started a conversation of its own for the recipient and in the sender's Gmail. The reply was built before its parent existed at Gmail: the parent had no thread id yet, and Gmail gives every message it sends a `Message-ID` of its own, replacing the one we write, so the parent's real id exists only once Gmail accepts it and is in our database only after the mailbox syncs. The reply went out with no thread id and no `In-Reply-To`/`References`.

## Fix

- **A reply waits for its parent.** When the scheduled-delivery worker prepares a reply whose parent, in the same inbox, has a scheduled send that is still on its way (not sent, still `ready`, due no later than the reply), it releases the claim and tries again in 5 seconds instead of sending. The retry is queued with a 5 s delay; if that enqueue fails, the recovery scan picks the reply up once its 5 s lease ends.
- **The wait is bounded.** A reply never waits past the parent's send time plus one delivery lease (5 minutes), the time a parent's own delivery may take before another worker takes it over. It never waits for a parent that Undo cancelled (its schedule is gone), that failed, whose delivery is unconfirmed, that is scheduled after the reply, or that lives in another inbox (a shared thread): those keep today's behavior and the reply goes at once.
- **The reply names the parent Gmail sent.** Headers still come from the parent's synced copy when there is one. When the parent was sent but has not synced yet, one `messages.get` by the Gmail id from the parent's send response supplies its `Message-ID` and `References`, and the reply is sent with the parent's Gmail thread id. A missing message gives no headers; other errors retry preparation as before.
- **The Gmail emulator replaces a supplied `Message-ID` on send**, as Gmail does (every API send on dev carried a Gmail-assigned id in place of ours). Imported and delivered mail keeps its own.

What the sender's Gmail shows: the reply under the message it answers, in one conversation, as the recipient sees it. The new end-to-end scenario checks both mailboxes and that the reply's `In-Reply-To` is the `Message-ID` Gmail gave the parent. One worker process prepares scheduled sends in turn, so in that scenario the reply is prepared after its parent is sent and before it syncs: it covers the header read from Gmail. The wait for a parent still being sent, and its bound, are covered by the delivery workflow's unit tests (`reply_whose_parent_is_still_being_sent_waits_without_submitting_or_failing` and `parent/test.rs`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/send_delivery.rs`

## Prior art

_not recorded_
