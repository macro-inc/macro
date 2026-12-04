---
pr: 8865
title: "fix(agents): restore the model selector and use it everywhere"
date: 2026-10-26
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.test.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/features/channel/Input/ComposerAddMenu.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/CursorConnectPage.test.tsx"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/components/cursor-default-model.tsx"
  - "apps/web/src/features/settings/tests/select-helpers.ts"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelEffortMenu.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelEffortMenu.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelSelector.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/modelCatalog.ts"
  - "apps/web/src/lib/core/util/composerMenuAnchor.test.ts"
  - "apps/web/src/lib/core/util/composerMenuAnchor.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/architecture/agent-effort.md"
severity: user-facing
source: backfilled
---

# fix(agents): restore the model selector and use it everywhere

[#8865](https://github.com/macro-inc/macro/pull/8865), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

#8377 (with the #8509 follow-up) replaced the model selector with a wide,
search-less two-column popover anchored to the Add button, dropped effort from
the model label, and swapped the effort list for a slider. This restores the
selector as it was before that change.

Separately, the same choice was made through different components depending on
where you were: chat had its own fixed dropdown and phone drawer, session
composers had a short-list popover plus their own touch sheet, and the
default-model settings fields fell back to a plain select for short catalogs.
Now every model choice goes through one component.

## Fix

- Restore `ModelCatalogPicker`, `ModelSelector`, `AgentModelSelector`,
  `AgentPicker` and `EffortSelector` to their pre-#8377 state; remove
  `ModelEffortMenu` (the slider) and the `composerMenuAnchor` helper. The Add
  menu, greeting and composer styling from #8377 are untouched.
- `ModelCatalogPicker` is the single model selector. It now owns the touch
  bottom sheet ("Choose a model", searchable, Suggested + More models),
  renders locked models dimmed with a lock that call `onLocked` (the paywall),
  and supports an icon-only `compact` trigger.
- Chat's `ModelSelector` (Home, chat blocks, Soup chat, message edit) is a thin
  wrapper over it. GPT-5.6 now sits under More models/search there, matching
  every other surface's Suggested list; the phone sheet drops its Done button
  and descriptions (tapping applies and closes).
- `AgentModelSelector` and `SessionModelSelector` drop the short-list popover
  and their separate touch paths.
- Settings → Agents default model and Cursor's default model always use the
  picker (including the loading state); `isLargeModelCatalog` is gone. The
  built-in Macro runtime's catalog is labelled through `modelLabel` there, so
  Settings shows `Sonnet 5.5` instead of `anthropic/claude-sonnet-5-5` and its
  Suggested section fills in.
- Guide updated in `docs/agent-guide/ai-chat.md`, `docs/architecture/agent-effort.md`
  and `apps/web/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/block-agent/component/EffortSelector.test.tsx`
- `apps/web/src/features/block-agent/ui/AgentModelSelector.test.tsx`
- `apps/web/src/features/settings/Agents.test.tsx`
- `apps/web/src/features/settings/CursorConnectPage.test.tsx`
- `apps/web/src/features/settings/Harness.test.tsx`
- `apps/web/src/features/settings/tests/select-helpers.ts`
- `apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx`
- `apps/web/src/lib/core/component/AI/component/input/ModelEffortMenu.test.tsx`
- `apps/web/src/lib/core/util/composerMenuAnchor.test.ts`

## Prior art

_not recorded_
