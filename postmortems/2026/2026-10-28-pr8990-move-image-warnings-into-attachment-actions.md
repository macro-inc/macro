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
source: backfilled
---

# fix(agents): move image warnings into attachment actions

[#8990](https://github.com/macro-inc/macro/pull/8990), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Text-only models showed a persistent image warning even when composing text or attaching documents. Keep the limitation beside the image action instead.

MACRO-01a15cbb-8cc8-783e-b239-bc330f931ef3

## Fix

- Remove the image-support banner from both agent composers.
- Split the combined upload choice into **Add photos** (images from your device) and **Add files** (documents and other files). Only Photos is unavailable when vision is explicitly unsupported; the + button and document picker remain available. Unknown capabilities retain their existing behavior.
- Add `disabledReason` to `Dropdown.Item` instead of hand-wrapping menu rows in tooltips. The row is dimmed like a disabled item and announced as disabled, with the reason as its accessible description. Selecting it does nothing and leaves the menu open.
  - **Desktop:** the reason (`"<Model> doesn't support images"`, using the model's house name) appears in a tooltip to the **right** of the row on hover or arrow-key focus, so it never covers the label or **Add files**. No text is added to the row. Kobalte's own `disabled` skips items during arrow-key navigation, so keyboard users could never reach the reason; this row stays reachable.
  - **Touch:** there is no hover and the app suppresses tooltips on touch, so the reason is the row's second line. The phone sheet already gives every row a second line, so the reason replaces the photo row's description there. On tablets, which use the desktop menu, the reason wraps under the row. I chose this over a tap-for-toast because people can read it without tapping something that looks inert. Other disabled menu items in the app show no reason at all, so there was no existing pattern to follow.
- Keep the existing toast and attachment filtering for images selected through Files, dropped, or pasted, including mixed image/document selections. Preserve unsent attachments when changing models.
- Narrow the Photos picker to images and restore the Files picker's original filter when reopening it.
- Update the shared English translation catalog, the Dropdown gallery (**Unavailable items**), regression coverage, and the AI agent guide.

Screenshots use the production menu components with a text-only model in an isolated browser fixture. Before is this PR's previous revision.

| | Before | After |
| --- | --- | --- |
| Desktop, hovering Add photos |  |  |
| Phone |  |  |

Hovering **Add files** shows no tooltip: 

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/ui/components/Dropdown.test.tsx`
- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/agents-view/views/ComposerAddMenu.test.tsx`
- `apps/web/src/features/block-agent/ui/AgentInput.test.tsx`
- `apps/web/src/features/channel/Input/tests/attach-files-action.test.tsx`

## Prior art

_not recorded_
