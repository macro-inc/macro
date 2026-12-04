---
pr: 12335
title: "fix(sync-service): keep slow shallow snapshot exports from blocking documents"
date: 2026-11-30
area: "sync-service"
crates:
  - "ai-editing-worker"
  - "collaboration"
  - "sync-service"
  - "sync_service_client"
paths:
  - "crates/sync_service_client/src/document_state.rs"
  - "packages/collaboration/src/collab/test-utils/test-server.ts"
  - "services/ai-editing-worker/AGENTS.md"
  - "services/ai-editing-worker/src/sync-document.ts"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/src/domain.rs"
  - "services/sync-service/src/domain/compact_snapshot.rs"
  - "services/sync-service/src/domain/compact_snapshot/test.rs"
  - "services/sync-service/src/domain/document.rs"
  - "services/sync-service/src/inbound/durable_object.rs"
  - "services/sync-service/src/inbound/durable_object/callbacks.rs"
  - "services/sync-service/src/inbound/durable_object/document_api.rs"
  - "services/sync-service/src/inbound/durable_object/document_effects.rs"
  - "services/sync-service/src/socket/protocol.rs"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
  - "services/sync-service/tests/document_atomic.test.ts"
severity: user-facing
source: backfilled
---

# fix(sync-service): keep slow shallow snapshot exports from blocking documents

[#12335](https://github.com/macro-inc/macro/pull/12335), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Documents with a long collaborative history could stop loading. Reads of
`/state?shallow=true` took over 4.5 s and the front worker answered 408,
WebSocket connects failed with "Expected 101", and other requests to the
same document (markdown body reads, blame) failed with them. A full `/state`
of the same document took under a second.

Every compact export (initial sync, peer snapshot requests, the alarm and
last-leave DSS reports, HTTP update publishes, `/state?shallow=true`) used
`ExportMode::ShallowSnapshot(state_frontiers)`. Loro 1.17 roots that
snapshot at the latest single-head critical version, which it finds by
walking down from the heads (`latest_single_head_critical_version` in
loro-internal's `dag.rs`). On each step it also queues the change's
same-peer predecessor unless an explicit dependency span contains it, even
when that predecessor is already an ancestor of the dependency. While the
frontier has concurrent heads over history where peers took turns, the
walk never narrows to one change, and the root falls back to where the
turns began. The export then checks the document out across nearly all of
its history: seconds on long-edited text, for a snapshot no smaller than
the full one.

The Durable Object runs one request or message at a time, so connects,
reads, alarms and closes queue behind that export. Nobody can connect to
make the edit that would merge the heads, so the document stays stuck.

Measured on synthetic documents of that shape (two writers taking turns,
then one concurrent edit each), in the worker under Miniflare:

| Document | Shallow read, before | after | Connect, before | after |
| --- | --- | --- | --- | --- |
| 2.4k changes, 78k ops | 348–411 ms | 13–15 ms | 374–680 ms | 11–16 ms |
| 4.2k changes, 570k ops | 4.7–4.8 s | 28–41 ms | 4.0–9.4 s | 17–20 ms |
| 7.6k changes, 594k ops | 10.8–12.0 s | 39–43 ms | 11.7–23.4 s | 22–25 ms |

A full snapshot of the 7.6k-change document is 688 KB; the shallow one
was 676 KB.

## Fix

```
export_compact_snapshot / document::shallow_snapshot
  └─ compact_snapshot::export(doc, document_id)
       walk Loro's root search from the heads, counting the ops it keeps
       (no root: the whole history), stopping past 4,000
         ≤ 1,000 ops ............................ ShallowSnapshot(state_frontiers)
         otherwise export Snapshot (full, cached by Loro)
           full > 2 MiB and ≤ 4,000 ops ......... ShallowSnapshot(state_frontiers)
           else ................................. the full snapshot
```

The walk is a port of Loro's search, including the extra predecessor,
because that predecessor decides how deep the real export goes. It stops
at its budget, so it costs well under a millisecond. Tests check its count
against what Loro's own shallow export keeps.

The 2 MiB limit keeps readers working: DSS accepts snapshot uploads up to
Axum's default 2 MiB body limit, and `/state` answers 413 above 4 MB. A
document whose history below the root overwrote a lot of content can have
a full snapshot many times the size of its shallow one, so it keeps the
shallow export while that costs at most 4,000 operations (about a third of
a second natively).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/sync-service/tests/document_atomic.test.ts`

## Prior art

_not recorded_
