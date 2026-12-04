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
source: enriched
---

# fix(agents): preserve model selector choices and focus

[#12189](https://github.com/macro-inc/macro/pull/12189), merged 2026-11-25.

## Symptom

A delayed model change or stale stored recents could overwrite a newer choice, and catalog refresh could move keyboard focus off the selected row.

## Root cause

The picker did not track newer speed decisions across pending confirmation, accepted stale persistence data, and rebuilt equivalent provider groups by object identity.

## Fix

The speed and recent-selection state preserve newer choices through delayed completions. `model-selection-list.tsx` keys groups with stable IDs and resolves labels through the interface's naming and translation paths.

## How it was found

The PR body identifies selector review findings from the earlier change.

## Prevention

`recent-agent-selections.test.ts`, `speed.test.ts`, and the agent composer and routine picker tests cover choice preservation and picker behavior.

## Prior art

- [#11919](https://github.com/macro-inc/macro/pull/11919): Selector work whose review identified these follow-ups.
