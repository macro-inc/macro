---
pr: 12764
title: "fix(email): let agent runs convert many attachments at once"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_e2e"
  - "email_service"
  - "sdk"
paths:
  - "crates/email/src/domain/draft_attachments.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/microsoft_gate.rs"
  - "crates/email_api_client/src/outbound/microsoft_gate/test.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/src/stack/environment.rs"
  - "crates/email_e2e/tests/attachment_documents.rs"
  - "packages/sdk/src/entities/email/attachment.test.ts"
  - "packages/sdk/src/entities/email/attachment.ts"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/drafts/attachment_error.rs"
  - "services/email_service/src/api/email/drafts/attachment_error/test.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound/attachment_access.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate.rs"
  - "services/email_service/src/outbound/email_api/gmail_gate/test.rs"
  - "services/email_service/src/outbound/email_api/mod.rs"
  - "services/email_service/src/outbound/message_source.rs"
  - "services/email_service/src/pubsub/label_write_sim/wiring.rs"
severity: user-facing
source: backfilled
---

# fix(email): let agent runs convert many attachments at once

[#12764](https://github.com/macro-inc/macro/pull/12764), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Agent programs that convert many email attachments to documents at once were answered `429 The email provider is busy` for most of them. The refusals came from Macro's own per-mailbox request gate, not from Gmail or Microsoft. The gate lets a few provider requests run per mailbox at a time (five for Gmail, three for Outlook) and refuses live requests as soon as those slots are busy. The SDK sent every `toDocument()` call at once, `forwardDraft` converted every attachment of a message in parallel, and the 429 carried no `Retry-After`.

## Fix

- **A queued live budget.** Both gates get a `LiveQueued` budget (`RateBudget::LiveQueued`, `RequestBudget::LiveQueued`). It has the live request window but one slot fewer than live: four of Gmail's five, two of Outlook's three. The last slot stays free for live work that is refused at once, such as sends, sync and calendar. A refused request waits up to 10 s for room in a waiting line of its own (`live_waiting`), as refused backfill and import requests already do. The line has twelve places per mailbox for Gmail and six for Outlook. Because the line is separate, backfill and import waiters can't fill it, and it can't fill theirs.
- **Only attachment reads use it.** The email service's `attachment_reads` (opening, downloading or converting an attachment) now use the queued budget. Every other live path, including mail sync, sends, calendar and `.eml` downloads, keeps the budget that refuses at once.
- **`Retry-After` on the 429.** An attachment or `.eml` read that is still refused carries the gate's or the provider's delay through `AttachmentError::RateLimited { retry_after }`. It answers `429` with `Retry-After` in whole seconds, rounded up, minimum one.
- **SDK.** Each client converts at most three attachments at once (`EmailAttachment.toDocument()`). Further calls wait their turn in call order, so a `Promise.all` over a message's attachments, and `forwardDraft`, are paced on the client. The queue is a promise queue with no timers, because code mode runs programs without them. The `toDocument()` doc says a 429 that still comes back did not run, and that the program should stop and report it rather than retry in a loop. The SDK is not published here.

## How it was found

_not recorded_

## Prevention

- Gate tests, Gmail and Outlook:
  - With every slot busy (and Gmail's backfill line full), a queued live request waits in its own line, while a plain live request is still refused.
  - The queued request is admitted only once two slots are free.
  - With the queued budget's slots taken, a plain live request still gets the last one.
- The 429 carries `Retry-After` in whole seconds.
- SDK:
  - `Promise.all` over seven `toDocument()` calls runs three at a time and starts them in call order.
  - `forwardDraft` never has more than three conversions in flight.
  - A 429 throws without another request.
- End to end, per provider: eight attachments of one message converted at once while the emulator answers each download after 2 s. With attachment reads on the plain live budget, both scenarios fail with 429. With this change both pass: 10 runs in a row on the final code, and 20 before the reserved slot was added.

## Prior art

_not recorded_
