---
pr: 8462
title: "fix(email): finish Gmail draft moves while Outlook writes are off"
date: 2026-10-21
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - ".sqlx/query-f5cb1e774ef1e84193928d9f704a3a5397934cdb3cb04092a4a6fded05970b9b.json"
  - "crates/email/src/domain/draft_transfer.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
severity: user-facing
source: backfilled
---

# fix(email): finish Gmail draft moves while Outlook writes are off

[#8462](https://github.com/macro-inc/macro/pull/8462), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

When you move a draft to another inbox, the transfer row is committed in `cleanup`. Only `run_transfers` (`DraftRetirementService`) moves it out of that state. But `pubsub_workers` started that worker only when `OUTLOOK_WRITES_ENABLED` was on, and that flag is off in every deployed environment. So every inbox move stayed in `cleanup`. The copy showed "move pending", and send or schedule failed with "Resolve the original draft before sending this copy". The client can't resolve the draft while the move is still pending.

I reproduced this on the local stack with the Outlook flags off. The Gmail-to-Gmail transfer was still in `cleanup` 74 seconds later, the operation reported `MOVE_PENDING`, and `POST /email/messages` returned 400.

## Fix

The worker now always runs. Most of its decisions only need the database. An original with no provider id is marked removed. A Gmail original with a provider id becomes the `move_original_remains` conflict, the same as when the flags are on. Only an Outlook original that needs a Graph inspect or delete call checks `writes_enabled`. With writes off, the worker releases that row and retries it later. It never calls Graph.

Before this change, a retry went through the terminal-outcome UPDATE. That bumped the transfer revision and queued a projection refresh every 30 seconds. KeepOriginal resolution checks the revision the client read, so a retry landing in between made it fail. Now a retry only drops its lease and reschedules the row.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
