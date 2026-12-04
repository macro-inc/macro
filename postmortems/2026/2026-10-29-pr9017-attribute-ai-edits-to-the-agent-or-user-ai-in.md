---
pr: 9017
title: "fix(sync-service): attribute AI edits to the agent or '<user> (AI)' in history and blame"
date: 2026-10-29
area: "sync-service"
crates:
  - "ai-editing-worker"
  - "collaboration"
  - "sync-service"
  - "web"
paths:
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
  - "apps/web/src/features/block-md/history/HistorySessionList.tsx"
  - "apps/web/src/features/block-md/history/author.test.ts"
  - "apps/web/src/features/block-md/history/author.ts"
  - "apps/web/src/features/block-md/history/utils.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/blame-tooltip/BlameTooltip.tsx"
  - "apps/web/src/lib/queries/sync/document-peers.ts"
  - "apps/web/src/lib/service-clients/service-sync/client.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/blameRow.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/blameRowActor.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/peerWithUserId.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/peerWithUserIdActor.ts"
  - "apps/web/src/lib/service-clients/service-sync/openapi.json"
  - "docs/agent-guide/documents.md"
  - "packages/collaboration/src/collab/ai-peer.ts"
  - "services/ai-editing-worker/AI_EDITING.md"
  - "services/ai-editing-worker/src/ai-editing/awareness/ai-peer.test.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/ai-peer.ts"
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/database/user-peer-mapping/migrations/0003_add_peer_actor.sql"
  - "services/sync-service/src/ai_peer.rs"
  - "services/sync-service/src/ai_peer/test.rs"
  - "services/sync-service/src/domain/models.rs"
  - "services/sync-service/src/inbound/durable_object.rs"
  - "services/sync-service/src/inbound/durable_object/document_api.rs"
  - "services/sync-service/src/inbound/durable_object/peer_ids.rs"
  - "services/sync-service/src/outbound/d1.rs"
  - "services/sync-service/tests/peer_attribution.test.ts"
severity: user-facing
source: backfilled
---

# fix(sync-service): attribute AI edits to the agent or '<user> (AI)' in history and blame

[#9017](https://github.com/macro-inc/macro/pull/9017), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

AI document edits showed the wrong author in history and blame (MACRO-019f9518-5cdb-7ada-a069-d9ee300b5482):

- The sync service recorded only the token's `user_id` for each peer. An agent's edits (token carries `actor: bot|<uuid>`) were attributed to the human it acted for. Blame showed that human; history collapsed every AI peer into "Macro".
- AI writers took peer ids from a 1000-wide block with a counter that restarts in every worker isolate. Later edit sessions re-registered the same peer ids, and `INSERT OR REPLACE` into `peer_user_map` rewrote who *earlier* AI edits belonged to. In practice that meant a random person.

## Fix

```
ai-editing-worker                sync-service (D1 peer_user_map)        web history / blame
nextAiPeerId() = 0xA1A1A1<<40    peer -> user_id, actor                 peerAuthorId(peer, record)
  + random 40 bits  ── register ─▶ (actor from the signed token)  ──▶  actor        → agent's name
  (never reused)                                                       AI peer      → "<user> (AI)"
                                                                       human peer   → user
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/history/author.test.ts`
- `services/ai-editing-worker/src/ai-editing/awareness/ai-peer.test.ts`
- `services/sync-service/tests/peer_attribution.test.ts`

## Prior art

_not recorded_
