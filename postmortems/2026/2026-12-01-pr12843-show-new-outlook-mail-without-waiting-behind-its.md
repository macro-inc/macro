---
pr: 12843
title: "fix(email): show new Outlook mail without waiting behind its import"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-b4f95cca617753f37ca1c43d29a3ab7c4cb9754707a832bcb81c01a7f4723e15.json"
  - ".sqlx/query-bd38ccfd54efedd8cf46a0058f77c40449914c1709db601609ac6939ebadb99c.json"
  - ".sqlx/query-d2bc6d8c591ca04b3752a82d27c13a05985cb7471e54a1b41f0d5d042fbafec5.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/mailbox_pg/projection.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/projection_order.rs"
  - "crates/macro_db_client/migrations/20261201181913_email_projection_outbox_claim_index.down.sql"
  - "crates/macro_db_client/migrations/20261201181913_email_projection_outbox_claim_index.up.sql"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/outbound/mailbox_projection/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): show new Outlook mail without waiting behind its import

[#12843](https://github.com/macro-inc/macro/pull/12843), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

New Outlook mail that arrives while its inbox imports can take tens of seconds, or minutes, to show in Mail after it is stored. Two causes, measured in production over an hour of sampled traces (each projection paired with the read that stored its message):

- **A refused attachment download left a message's other attachments claimed.** A projection pass claims all of a message's attachment uploads before it downloads any, and stopped at the first failure, releasing only that attachment. Microsoft's request gate often refuses a download while the mailbox imports, because the import's reads hold the mailbox's Graph slots. Every later try then found the other attachments claimed, as if by another worker (`attachment_upload_pending`), and backed off 30, 60 and 120 s until the claims expired after three minutes. About one import message in twenty took this path and showed about three and a half minutes after it was stored; new mail can take it too while its inbox is busy (one message in the sample).
- **Projections were claimed first in, first out across every mailbox.** New mail's projection (the step that refreshes open lists and sends the notification) waited behind every queued import message. Production's queue is short today, because import reads are slow (new mail waits under a second at the 90th percentile), but a single loop during a re-import on dev showed new mail 31–43 s after it was stored, and faster import reads will build the same backlog in production.

## Fix

- `release_unprocessed` (`services/email_service/src/outbound/mailbox_projection.rs`): a pass that stops early releases the upload claims of the attachments it never reached, each only while the claim is still the one this pass took, so the event's next try, a second later after a gate refusal, takes them again. Gmail's inbox sync already releases the claims of a refused fetch.
- `claim_projection` (`crates/email/src/outbound/mailbox_pg/projection.rs`) orders by whether the event is an import message, then `available_at`, then `id`:

```
new mail, removals, organization and link changes   oldest first
import messages                                     oldest first
```

  The flag is read from the payload (`is_import`, which every writer already sets) through the expression index `email_projection_outbox_claim`, so there is no new column and no writer changes. Import messages wait only while non-import events are due, which new mail's arrival rate bounds; among imports, first in first out stays fair because import reads, and so their projections, are spread across mailboxes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
