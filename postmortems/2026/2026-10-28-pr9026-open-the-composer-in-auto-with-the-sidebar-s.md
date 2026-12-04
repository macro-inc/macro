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
source: enriched
---

# fix(agents): open the composer in Auto with the sidebar's sparkle icon

[#9026](https://github.com/macro-inc/macro/pull/9026), merged 2026-10-28.

## Symptom

A new composer could reopen in Chat or Code because it remembered the last selection. The Auto glyph was hard to recognize.

## Root cause

`createWorkspaceMode` persisted a per-user composer mode, and `NewChatPage.tsx` used the magic-wand icon.

## Fix

`workspace-mode.ts` initializes a mount-local Auto signal. `NewChatPage.tsx` uses the sidebar sparkle icon, and local runtime setup returns to Auto while retaining the coding agent choice.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/primitives/workspace-mode.test.ts` and `views/NewChatPage.test.tsx` cover mode initialization and composer behavior.

## Prior art

None found.
