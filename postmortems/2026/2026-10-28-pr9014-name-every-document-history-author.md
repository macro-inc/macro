---
pr: 9014
title: "fix(sync-service): name every document history author"
date: 2026-10-28
area: "sync-service"
crates:
  - "sync-service"
  - "web"
paths:
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
  - "apps/web/src/features/block-md/history/utils.ts"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/src/cf_worker.rs"
  - "services/sync-service/src/constants.rs"
  - "services/sync-service/src/d1.rs"
  - "services/sync-service/src/domain/document.rs"
  - "services/sync-service/src/domain/document/test.rs"
  - "services/sync-service/src/durable_object.rs"
  - "services/sync-service/src/durable_object/document_api.rs"
  - "services/sync-service/src/durable_object/peer_ids.rs"
  - "services/sync-service/src/socket/protocol.rs"
  - "services/sync-service/tests/peer_authors.test.ts"
severity: user-facing
source: backfilled
---

# fix(sync-service): name every document history author

[#9014](https://github.com/macro-inc/macro/pull/9014), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Document history sometimes listed an author as "Unknown" next to a real
editor. History names each Loro peer from sync-service's `peer_user_map`, and
that map was only written when a client sent `PeerRegisterId`. Every other way
operations reach a document left their peers unmapped:

- `/initialize`: markdown and Notion imports, uploads, and seeded documents
  start from a snapshot built by lexical-service, with its own peer.
- `/copy`: the copy carries the source's whole history, but none of its
  peer mappings (they are keyed by document).
- HTTP `/update`: never recorded a mapping.
- WebSocket updates under a peer the client didn't register (the client
  registers its peer once at start; a changed peer id or offline edits
  replayed under an older one arrive unregistered).

AI peers were already named from the reserved peer block, so they were not
the cause.

MACRO-019fae59-6853-7564-8b47-8449a3cf0a6c

## Fix

Each write path maps the peers its operations carry, read from the update or
snapshot blob itself (`writing_peers`), so a retried write that changes
nothing still maps them. Implicit mappings use `INSERT OR IGNORE`: an explicit
registration or an earlier mapping always wins.

```
WebSocket update ──┐
HTTP /update ──────┼─ peers in blob ─► peer_user_map (user from token)
/copy ─────────────┼─ source rows ───► peer_user_map (copied first)
/initialize ───────┘─ peers in blob ─► peer_user_map ("system", if unmapped)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/sync-service/tests/peer_authors.test.ts`

## Prior art

_not recorded_
