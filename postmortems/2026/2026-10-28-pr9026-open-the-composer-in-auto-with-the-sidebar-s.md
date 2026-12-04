---
pr: 9026
title: "fix(agents): open the composer in Auto with the sidebar's sparkle icon"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/primitives/workspace-mode.test.ts"
  - "apps/web/src/features/agents-view/primitives/workspace-mode.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/local-runtime/local-runtime-setup.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(agents): open the composer in Auto with the sidebar's sparkle icon

[#9026](https://github.com/macro-inc/macro/pull/9026), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Auto's magic-wand glyph read as a bone, and the composer reopened on whatever mode was last picked, so Auto was rarely the default.

## Fix

- Auto uses the sparkle icon the sidebar shows for Agents.
- The Auto/Chat/Code mode is no longer persisted: every composer opens in Auto, and a Chat or Code choice lasts while it is mounted.
- Local runtime setup opens the composer in Auto, with the new agent remembered as the usual coding agent.
- Agent guide updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/primitives/workspace-mode.test.ts`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`

## Prior art

_not recorded_
