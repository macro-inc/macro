---
pr: 12189
title: "fix(agents): preserve model selector choices and focus"
date: 2026-11-25
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/core/agent-picker-groups.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agents-view/views/shared/model-selection-list.tsx"
  - "apps/web/src/features/agents-view/views/shared/model-selector-identity.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/context/recent-agent-selections.test.ts"
  - "apps/web/src/features/block-agent/context/recent-model-selections.ts"
  - "apps/web/src/features/routines/views/routine-execution-picker.test.tsx"
  - "apps/web/src/lib/core/component/AI/signal/speed.test.ts"
  - "apps/web/src/lib/core/component/AI/signal/speed.ts"
  - "apps/web/src/lib/i18n/locales/en/agent-controls.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): preserve model selector choices and focus

[#12189](https://github.com/macro-inc/macro/pull/12189), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Follow up on the selector review in #11919. A delayed model change or stale stored history could overwrite a newer choice, catalog refreshes could replace the focused row, and some labels bypassed host names or interface translations.

## Fix

Explicit speed choices carry a revision so a completed in-memory model change cannot replace a newer speed choice. Recents compare observed storage payloads and advance that observation after confirmed writes. Provider sections retain stable identities across equivalent catalog refreshes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/block-agent/component/AgentComposer.test.tsx`
- `apps/web/src/features/block-agent/context/recent-agent-selections.test.ts`
- `apps/web/src/features/routines/views/routine-execution-picker.test.tsx`
- `apps/web/src/lib/core/component/AI/signal/speed.test.ts`

## Prior art

_not recorded_
