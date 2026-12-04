---
pr: 9078
title: "fix(agents): mark failed sessions with a red dot"
date: 2026-10-29
area: "agents"
crates:
  - "agent_fold"
  - "folds"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/components/AgentSessionRow.tsx"
  - "apps/web/src/features/agents-view/core/conversation-state.ts"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/debug/replay/Replay.tsx"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/fold/state.rs"
  - "crates/folds/agent_fold/src/domain/model/metadata.rs"
  - "crates/folds/agent_fold/src/domain/test/interactions.rs"
  - "crates/folds/agent_fold/src/domain/test/notifications.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261028231646_agent_session_failed_turn.sql"
  - "crates/macro_db_client/migrations/20261028234010_validate_agent_session_failed_turn.sql"
  - "docs/agent-guide/ai-chat.md"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: backfilled
---

# fix(agents): mark failed sessions with a red dot

[#9078](https://github.com/macro-inc/macro/pull/9078), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Failed agent turns look like ordinary idle sessions in Home and Agents.

## Fix

- Show a small red dot in the existing row status position; open the session to read its existing error details.
- Preserve terminal failure in the existing persisted turn projection. Install and validate the widened database constraint in separate transactions.
- Clear failure when another turn starts and keep the composer ready to send that next prompt.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentComposer.test.tsx`

## Prior art

_not recorded_
