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
source: enriched
---

# fix(agents): open focused composer from create shortcut

[#6590](https://github.com/macro-inc/macro/pull/6590), merged 2026-09-18.

## Symptom

The Create Agent shortcut launched a separate composer modal.

## Root cause

`componentRegistry.tsx` registered `agent-session-compose` with its own `ComposeAgentSession` instead of using the Agents workspace composer.

## Fix

`openAgentComposer` navigates to the Agents page and requests focus for its new-chat input, preserving the workspace draft. `AgentsView.tsx` handles the request even when the target workspace is already mounted.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/primitives/open-composer.test.ts` adds opener coverage.

## Prior art

None found.
