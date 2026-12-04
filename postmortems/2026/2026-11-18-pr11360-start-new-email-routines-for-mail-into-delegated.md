---
pr: 11360
title: "fix(routines): start new-email routines for mail into delegated inboxes"
date: 2026-11-18
area: "routines"
crates:
  - "agent_harness_service"
  - "docs"
  - "scheduled_action"
  - "sdk"
paths:
  - ".sqlx/query-6a8b66f8a63b9aaa5ef3db2eddeac5d8327b32c59ceb125f202d2a3fb933744c.json"
  - "apps/docs/product/routines.mdx"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/event_runs.rs"
  - "crates/scheduled_action/src/domain/event_runs/admission.rs"
  - "crates/scheduled_action/src/domain/event_runs/admission/test.rs"
  - "crates/scheduled_action/src/domain/event_runs/test_support.rs"
  - "crates/scheduled_action/src/domain/event_trigger.rs"
  - "crates/scheduled_action/src/outbound.rs"
  - "crates/scheduled_action/src/outbound/pg_event_run_repo/test.rs"
  - "crates/scheduled_action/src/outbound/pg_inbox_delegates.rs"
  - "crates/scheduled_action/src/outbound/pg_inbox_delegates/test.rs"
  - "crates/scheduled_action/tests/event_routines.rs"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk/src/entities/routines/namespace.ts"
  - "services/agent_harness_service/src/scheduling.rs"
severity: user-facing
source: backfilled
---

# fix(routines): start new-email routines for mail into delegated inboxes

[#11360](https://github.com/macro-inc/macro/pull/11360), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A **New email received** routine started only for mail into inboxes its owner
connected themselves. An inbox delegated to them (multi-inbox: a
`macro_user_links` edge from the inbox's owner to them) is one of their inboxes
everywhere else in the app: it is in their inbox list, they read and send from
it, and they are notified of its mail. Its mail never started their routines,
because admission required the event's inbox owner to be the routine's owner
(`IncomingEvent::is_for_owner`). Production traces show such mail admitting
nothing for the delegate's routine.

## Fix

Admission now treats received mail as being for the inbox's owner and for
every account that inbox is delegated to. That is the only behavior; no
routine has to opt in, so existing routines pick it up on deploy. A later
change adds an inbox filter for routines that want fewer inboxes.

```
email.message_received (inbox L, owner O)
  └─ candidate routines (every enabled new-email routine, paged)
       ├─ owner == O                 → admit (unchanged)
       ├─ owner != O, first such one → InboxDelegates.delegates(O, L), once per event
       │                               owner ∈ delegates → admit
       └─ otherwise                  → skip
     each admitted owner still passes CurrentOwnerAccess.authorize (unchanged)
```

The delegation is an audience rule, never an access grant: every owner is still
authorized against the thread before a run is admitted, as before. A failed
lookup fails intake like a failed access check, so the event is redelivered
instead of being dropped.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/scheduled_action/src/domain/event_runs/test_support.rs`
- `crates/scheduled_action/tests/event_routines.rs`

## Prior art

_not recorded_
