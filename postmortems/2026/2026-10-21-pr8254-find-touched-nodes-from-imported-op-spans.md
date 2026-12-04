---
pr: 8254
title: "fix(sync-service): find touched nodes from imported op spans"
date: 2026-10-21
area: "sync-service"
crates:
  - "sync-service"
paths:
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
  - "services/sync-service/tests/multi_writer_history.test.ts"
severity: user-facing
source: enriched
---

# fix(sync-service): find touched nodes from imported op spans

[#8254](https://github.com/macro-inc/macro/pull/8254), merged 2026-10-21.

## Symptom

Some Markdown documents timed out during initial sync and opened from stale data. AI edits to the same documents could fail with `502 initial sync failed`.

## Root cause

Blame tracking called `LoroDoc::diff` on every imported update, forcing history checkouts. Multi-writer updates backed up behind the durable object's mutation barrier until connects timed out.

## Fix

The sync state uses imported operation spans to identify touched nodes for blame tracking. This makes the work proportional to the update and reduces time spent inside the mutation barrier.

## How it was found

Production logs showed initial-sync timeouts. A multi-writer Miniflare benchmark reproduced the acknowledgement backlog.

## Prevention

`services/sync-service/src/state/test.rs` covers touched-node tracking. `services/sync-service/tests/multi_writer_history.test.ts` covers import performance on interleaved histories.

## Prior art

None found.
