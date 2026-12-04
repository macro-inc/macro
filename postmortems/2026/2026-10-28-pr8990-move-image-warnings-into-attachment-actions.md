---
pr: 8990
title: "fix(agents): move image warnings into attachment actions"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Dropdown.docs.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/views/ComposerAddMenu.test.tsx"
  - "apps/web/src/features/agents-view/views/ComposerAddMenu.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/state/image-input.ts"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/block-agent/ui/attachment-menu.tsx"
  - "apps/web/src/features/channel/Input/ComposerAddMenu.tsx"
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/channel/Input/tests/attach-files-action.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): move image warnings into attachment actions

[#8990](https://github.com/macro-inc/macro/pull/8990), merged 2026-10-28.

## Symptom

Text-only agent models showed a persistent image warning while the user wrote text or attached documents.

## Root cause

The composer displayed the model's image limitation globally and grouped photos and documents into one upload action.

## Fix

`ChatComposer.tsx` and the agent attachment menu split photo and file actions and remove the persistent banner. `Dropdown.tsx` exposes an accessible disabled reason for the photo action when the model explicitly lacks image support.

## How it was found

_not recorded_

## Prevention

`Dropdown.test.tsx`, `ChatComposer.test.tsx`, `ComposerAddMenu.test.tsx`, `AgentInput.test.tsx`, and `attach-files-action.test.tsx` cover the menu and upload behavior.

## Prior art

- [#7842](https://github.com/macro-inc/macro/pull/7842): Introduced attachment handling based on model vision capability.
