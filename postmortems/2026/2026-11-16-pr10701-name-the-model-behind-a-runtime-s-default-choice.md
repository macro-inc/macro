---
pr: 10701
title: "fix(agents): name the model behind a runtime's default choice"
date: 2026-11-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/MobileAgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.ts"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/lib/core/component/AI/constant/model-label.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-label.ts"
severity: user-facing
source: backfilled
---

# fix(agents): name the model behind a runtime's default choice

[#10701](https://github.com/macro-inc/macro/pull/10701), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Claude Code lists its own default model as `default`, so agents on it (including every Macro computer's agent) showed "default" in Settings → Agents and "Default (recommended)" in model pickers, never the model that actually runs.

## Fix

- `modelLabel` takes the option's description. For a `default` choice, it reads the resolved model that Claude Code ACP puts in the description (`Opus 4.8`, `claude-opus-4-8`, or an older SDK's `(currently Sonnet 4.5)`) and shows **Opus 4.8 (default)**. A `default` that the runtime named itself, such as Cursor's Auto, keeps its name.
- New `catalogModelLabel(id, options)`. Session pills, composers, agent pickers and the Settings model picker now pass the description through it.
- The Settings agent list loads model catalogs only for runtimes that have an agent on `default`, so it can name that model.

Macro agent session: https://macro.com/app/agent/bf97f918-5798-560f-b633-bf3255b9b95d

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Agents.test.tsx`
- `apps/web/src/lib/core/component/AI/constant/model-label.test.ts`

## Prior art

_not recorded_
