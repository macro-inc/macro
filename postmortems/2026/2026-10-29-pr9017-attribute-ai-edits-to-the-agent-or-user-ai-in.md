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
source: enriched
---

# fix(sync-service): attribute AI edits to the agent or '<user> (AI)' in history and blame

[#9017](https://github.com/macro-inc/macro/pull/9017), merged 2026-10-29.

## Symptom

AI document edits could appear under the wrong person in history or blame. History could
also summarize distinct AI authors under one generic label.

## Root cause

Sync stored the token's human user ID without its actor. AI peer allocation used a small
counter restarted by each worker isolate, and registering a reused peer could overwrite
earlier attribution.

## Fix

`services/ai-editing-worker/` and the sync service use a much larger reserved AI peer
range with randomized IDs. Sync records the signed actor on the peer mapping.
`apps/web/src/features/block-md/history/author.ts` and the blame tooltip resolve the
agent or the user acting through AI.

## How it was found

_not recorded_

## Prevention

`services/ai-editing-worker/src/ai-editing/awareness/ai-peer.test.ts` and
`services/sync-service/src/ai_peer/test.rs` cover peer IDs.
`services/sync-service/tests/peer_attribution.test.ts` covers sync attribution.

## Prior art

- [#9014](https://github.com/macro-inc/macro/pull/9014): Also corrects document history author resolution.
- [#6965](https://github.com/macro-inc/macro/pull/6965): Also addresses attribution for AI document edits.
