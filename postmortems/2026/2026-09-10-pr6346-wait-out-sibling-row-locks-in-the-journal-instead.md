---
pr: 6346
title: "fix(cursor): wait out sibling row locks in the journal instead of fencing"
date: 2026-09-10
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - ".sqlx/query-9e595b74206ab19e5d5fe85e7e730254799266365a092d62e246c0eddf6a63ab.json"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/outbound/postgres_journal.rs"
severity: user-facing
source: enriched
---

# fix(cursor): wait out sibling row locks in the journal instead of fencing

[#6346](https://github.com/macro-inc/macro/pull/6346), merged 2026-09-10.

## Symptom

Development agent turns failed while streaming with “Cursor journal writer fenced out.”

## Root cause

The journal used `FOR UPDATE NOWAIT` and interpreted normal contention with the session actor's log write as a lost claim.

## Fix

Restore blocking `FOR UPDATE` in `crates/cursor_cloud_agents/src/outbound/postgres_journal.rs` and compare the fence after acquiring the lock. Add tracing around ingestion and journal operations.

## How it was found

Traces and database records showed a successful same-owner log write between appends with the fence unchanged.

## Prevention

No new regression test added.

## Prior art

- [#6327](https://github.com/macro-inc/macro/pull/6327): introduced the nonblocking row lock and contention error.
