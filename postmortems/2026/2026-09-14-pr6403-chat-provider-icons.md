---
pr: 6403
title: "fix: chat provider icons"
date: 2026-09-14
area: "repo"
crates:
  - "agent_inmem"
  - "web"
paths:
  - "apps/web/src/features/chat/SoupChatInput.test.tsx"
  - "apps/web/src/features/chat/SoupChatInput.tsx"
  - "apps/web/src/features/entity/components/ChatProviderIcon.test.tsx"
  - "apps/web/src/features/entity/components/ChatProviderIcon.tsx"
  - "apps/web/src/features/home/home-recent-sessions.test.tsx"
  - "apps/web/src/features/home/home-recent-sessions.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx"
  - "apps/web/src/lib/core/component/AI/util/storage.test.ts"
  - "apps/web/src/lib/core/component/AI/util/storage.ts"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/agent/test/model_selection.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix: chat provider icons

[#6403](https://github.com/macro-inc/macro/pull/6403), merged 2026-09-14.

## Symptom

Recent chat rows could show an incorrect or missing provider icon for saved chats, including chats opened after a background send.

## Root cause

`ChatProviderIcon` parsed stored IDs through the current model picker and recent sessions omitted the server model. Background sends also did not persist their selected model.

## Fix

Keep raw stored model IDs for provider lookup, pass the saved session model as fallback, and persist the selected model in `SoupChatInput.tsx`. Return current model configuration on resume and changes in `agent_inmem/src/domain/agent.rs`.

## How it was found

_not recorded_

## Prevention

`ChatProviderIcon.test.tsx`, `home-recent-sessions.test.tsx`, and `SoupChatInput.test.tsx` cover provider selection. `agent_inmem/src/domain/agent/test/model_selection.rs` verifies advertised and actual models match.

## Prior art

None found.
