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
source: enriched
---

# fix(email): keep a reply to a message still being sent in its thread

[#13301](https://github.com/macro-inc/macro/pull/13301), merged 2026-12-03.

## Symptom

Replying to an outgoing Gmail message still in its undo or delivery window could start a separate conversation.

## Root cause

The worker prepared the reply before its parent's provider message ID was available.

## Fix

Scheduled delivery checks a same-inbox parent and releases the reply claim to wait for an eligible pending parent. The wait is bounded, so cancelled or overdue parents cannot stall the reply indefinitely.

## How it was found

_not recorded_

## Prevention

`email/src/domain/scheduled_delivery/parent/test.rs` covers waiting rules, and `scheduled_delivery/test.rs` checks the claim outcome.

## Prior art

None found.
