---
pr: 11248
title: "fix(email): stop parking Outlook import reads for 90 s when busy"
date: 2026-11-18
area: "email"
crates:
  - "calendar_service"
  - "email"
  - "email_api_client"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-320513b1f3edf65cf0650b937090cc4fe1580a8d30a6e49bbf82031460426a74.json"
  - ".sqlx/query-43d3ba91993e0ca91a2f306d9deae5c35e8d8cee8c31245f1b8a452592d7e2e2.json"
  - ".sqlx/query-bec71846da0a7773845df84af3c84e0b6e56a5ee6d0994da06d31eefd20a42b7.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_reads.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/microsoft_gate.rs"
  - "crates/email_api_client/src/outbound/microsoft_gate/test.rs"
  - "crates/macro_db_client/migrations/20261118101003_email_message_reconciliation_import_queued_index.sql"
  - "docs/runbooks/outlook-sync.md"
  - "infra/stacks/monitoring/monitors/outlook-sync.ts"
  - "services/calendar_service/src/main.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/mailbox_sync_worker.rs"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
  - "services/email_service/src/pubsub/link_manager/worker.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop parking Outlook import reads for 90 s when busy

[#11248](https://github.com/macro-inc/macro/pull/11248), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Outlook imports ran far below what Graph allows a mailbox. Every Graph request
passes the per-mailbox Redis gate (three requests in flight, 9,000 per ten
minutes). When the three slots were taken, the gate refused the request and
asked for a retry when the oldest permit's lease would expire: up to 90 s,
because the lease outlasts the Graph timeout so that a crashed caller's slot
frees itself. A request finishes in about 100 ms, so the slot was free again
long before then.

Several sync workers claim the same importing mailbox's work, so most of them
were refused and their messages and folder pages parked for about 90 s each.
On average the mailbox used fewer than one of its three slots. A parked folder
page also stops feeding new messages to the import, and a small mailbox's first
sync took minutes for a handful of messages.

## Fix

```
                      shared per mailbox: in-flight set, request window, cooldown
                                   │
  Live   (calendar, user actions, live sync) ── up to 3 in flight, 9,000/window
                                   │            refused → retry in 1 s
  Import (an import's folder walk, message reads) ── up to 2 in flight, 7,500/window
                                                refused → 2 per mailbox wait ≤ 20 s for
                                                room, the rest retry in 1 s
```

- A concurrency refusal asks for a retry in a second, as the Gmail gate does.
  The 90 s lease still frees a crashed caller's slot, but it is no longer used
  as a retry delay.
- The gate takes a `RequestBudget`. Both budgets count against the same Redis
  state, so together they never exceed the mailbox's limits; the import budget
  only stops lower, so an import cannot take the last slot or the end of the
  window from calendar sync, new mail and the user's own actions. Up to two
  refused import requests per mailbox (one per import slot) wait in the gate
  for room and take a freed slot at once; the rest defer, so one mailbox cannot
  hold every sync worker. A message read takes two requests, so the two
  import slots cap an import near one message per Graph round trip.
- A waiting request re-runs the admission script every 100 ms, about once per
  Graph request. Two waiters cost an importing mailbox about 20 script calls a
  second on the shared Redis. Each waiter is a sync loop, so the total is
  bounded by the number of loops. On a local bench (eight workers on one
  importing mailbox, real Redis), polling every 50 ms or 200 ms imported at the
  same pace as 100 ms. Polling every 25 ms was about 9% faster when requests
  took 110 ms and no faster when they took 300 ms, at four times the calls.
- `MailboxSyncService` reads through two gateways: an import's folder pages
  and messages go through the import budget, everything else through the live
  one.
- The sync loop claims a due folder page before every message read. A gate
  refusal used to end a worker's cycle early, so the next cycle soon claimed
  another folder page. Now that a busy mailbox waits instead, cycles run all 32
  message reads, and a folder with new mail waited behind them.
- An import round's folder reads its next page only while its mailbox has
  fewer than 200 import messages due (two pages); otherwise it is put back
  for 10 s without a Graph request. Messages backed off after their own
  failures don't count, so they never hold the walk. Without the 90 s deferral, the walk queued
  a whole import within minutes, and message claims are first in, first out

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/11248)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
