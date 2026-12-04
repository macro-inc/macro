---
pr: 6590
title: "fix(agents): open focused composer from create shortcut"
date: 2026-09-18
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx"
  - "apps/web/src/features/agents-view/primitives/open-composer.test.ts"
  - "apps/web/src/features/agents-view/primitives/open-composer.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-agent/component/AgentPicker.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentPicker.tsx"
  - "apps/web/src/features/block-agent/component/ComposeAgentSession.test.tsx"
  - "apps/web/src/features/block-agent/component/ComposeAgentSession.tsx"
  - "apps/web/src/features/block-agent/component/SessionStartToggle.test.tsx"
  - "apps/web/src/features/block-agent/component/SessionStartToggle.tsx"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.test.ts"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.ts"
  - "apps/web/src/features/block-agent/component/create-session-start-mode.test.ts"
  - "apps/web/src/features/block-agent/component/create-session-start-mode.ts"
  - "apps/web/src/features/command/Launcher.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(agents): open focused composer from create shortcut

[#6590](https://github.com/macro-inc/macro/pull/6590), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Replace the Create Agent modal with navigation to the Agents page, focusing the new-chat input while preserving existing drafts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx`
- `apps/web/src/features/agents-view/primitives/open-composer.test.ts`
- `apps/web/src/features/block-agent/component/AgentPicker.test.tsx`
- `apps/web/src/features/block-agent/component/ComposeAgentSession.test.tsx`
- `apps/web/src/features/block-agent/component/SessionStartToggle.test.tsx`
- `apps/web/src/features/block-agent/component/compose-agent-session-options.test.ts`
- `apps/web/src/features/block-agent/component/create-session-start-mode.test.ts`

## Prior art

_not recorded_
