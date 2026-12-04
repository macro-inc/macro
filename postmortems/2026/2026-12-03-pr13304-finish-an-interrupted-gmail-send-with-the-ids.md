---
pr: 13304
title: "fix(email): finish an interrupted Gmail send with the ids Gmail returned"
date: 2026-12-03
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_e2e"
  - "email_scheduled_service"
  - "email_service"
  - "gmail_emulator"
  - "macro_db_client"
paths:
  - ".sqlx/query-9edcb307e35ea2be62d3bc1759818c8d79d14d6c36b2b7f165060f8868c86172.json"
  - ".sqlx/query-a863e456a19bb833deeaa88dcd7eec8b4ad6f26b97d50096056d1ed6fd8800f9.json"
  - ".sqlx/query-cbe9ae0d3352631c4014d918c8a0da3de2a436368b81d0b12bcbab85a0f36ef2.json"
  - ".sqlx/query-e4e74ece76de0f62d84e5a0c836583accdede921e63d647ed13c75d0c7be3d25.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/scheduled_delivery.rs"
  - "crates/email/src/domain/scheduled_delivery/state.rs"
  - "crates/email/src/domain/scheduled_delivery/state/test.rs"
  - "crates/email/src/domain/scheduled_delivery/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/scheduled.rs"
  - "crates/email/src/outbound/scheduled_delivery_pg.rs"
  - "crates/email/src/outbound/scheduled_delivery_pg/test/claims.rs"
  - "crates/email/src/outbound/scheduled_delivery_pg/test/support.rs"
  - "crates/email_db_client/src/messages/scheduled/delivery.rs"
  - "crates/email_e2e/tests/send_delivery.rs"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/control.rs"
  - "crates/gmail_emulator/src/fault.rs"
  - "crates/gmail_emulator/src/gate.rs"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/gmail_emulator/src/state.rs"
  - "crates/gmail_emulator/src/test/control.rs"
  - "crates/gmail_emulator/src/test/faults.rs"
  - "crates/macro_db_client/migrations/20261203120002_email_scheduled_delivery_provider_ids.sql"
  - "services/email_scheduled_service/README.md"
  - "services/email_scheduled_service/src/outbound.rs"
  - "services/email_scheduled_service/src/test.rs"
  - "services/email_service/src/outbound/scheduled_delivery.rs"
severity: user-facing
source: backfilled
---

# fix(email): finish an interrupted Gmail send with the ids Gmail returned

[#13304](https://github.com/macro-inc/macro/pull/13304), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A Gmail send whose worker stopped after Gmail accepted it, but before the worker marked it sent, stayed "Delivery unconfirmed. Your email may already have been sent." for good, and the next worker looked it up again every few minutes. Reconciliation looks a send up in Gmail by the `Message-ID` we wrote, and Gmail replaces that id on every API send, so the lookup never matches. The ids Gmail returned were held only in the stopped worker's memory, until the completion transaction that never committed.

## Fix

- **Gmail's answer is recorded as soon as it arrives.** Once `messages.send` answers, one single-row update writes Gmail's message and thread ids onto the schedule row (`delivery_provider_id`, `delivery_provider_thread_id`) before the completion transaction. The update is fenced by the submission, not the claim: it matches only the row whose `delivery_message_id` is the header this attempt sent, and only while the send is submitted and not yet sent. A worker whose lease passed while Gmail was answering can still record what Gmail said about its own submission. A record that fails or is fenced never stops completion; it is logged.
- **Reconciliation adopts recorded ids.** A claim now carries the recorded answer and the submission time. When ids were recorded, the reconciling worker completes the send with them as it would after a normal send, with no Gmail call. When none were recorded, it searches Gmail as before.
- **The lookup ends a day after submission.** A send with no recorded answer is looked up for `RECONCILIATION_WINDOW_SECONDS` (24 h) after `delivery_started_at`. Past that, a claim resolves to the new `DeliveryMode::Unresolved`: the worker pauses it as unconfirmed without calling Gmail. The recovery sweep also stops selecting unconfirmed sends past the window that have no recorded ids. The send's status stays unconfirmed.
- **Test support: the Gmail emulator can hold an answer.** A fault with `held` takes effect at once and keeps its answer until `release_held_answers` (`POST /_emulator/faults/release`). The e2e scenario uses it to lock the message before Gmail answers, instead of counting on a fixed delay.

What the person sees: a Gmail send interrupted after Gmail accepted it shows Sent once the next worker takes it over (after the lease and the next sweep), and its recipients have it once. Macro's copy carries Gmail's ids, so sync matches Gmail's copy to it as after a normal send. A send interrupted before Gmail's answer reached the worker still shows the unconfirmed panel, as today. A day after its submission it is no longer looked up, and Check status, which re-reads the send's state, keeps showing it unconfirmed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/send_delivery.rs`

## Prior art

_not recorded_
