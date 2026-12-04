---
pr: 9560
title: "fix(agents): remember the last picked effort for new conversations"
date: 2026-11-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/primitives/preferred-effort.test.ts"
  - "apps/web/src/features/agents-view/primitives/preferred-effort.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): remember the last picked effort for new conversations

[#9560](https://github.com/macro-inc/macro/pull/9560), merged 2026-11-04.

## Symptom

New conversations lost the selected reasoning effort after sending or switching modes.

## Root cause

In `NewChatPage.tsx`, effort was treated as a one-shot composer override and cleared on those transitions.

## Fix

The composer stores effort per signed-in user, runtime, and model through `preferred-effort.ts`. It restores a saved value only while the model offers it.

## How it was found

_not recorded_

## Prevention

`preferred-effort.test.ts` and `NewChatPage.test.tsx` check saved effort and its reuse.

## Prior art

None found.
