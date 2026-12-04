---
pr: 6955
title: "fix(agents): collapse queued prompts into scrollable previews"
date: 2026-09-29
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-changes/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): collapse queued prompts into scrollable previews

[#6955](https://github.com/macro-inc/macro/pull/6955), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Show queued prompts as compact, single-line previews, including long messages. Clicking a row opens a bounded, scrollable editor; opening another row collapses the previous one. All messages remain reachable in the scrollable queue without a separate “more queued” control.
- Preserve autosave, read-only permissions, removal, and composer keyboard navigation. Escape collapses the editor and restores focus to its preview; collapsing keeps edits and editor state.
- Extend the debug gallery with a long prompt and working edit/remove controls, and update the app agent guide.

## How it was found

_not recorded_

## Prevention

- 28 focused tests, TypeScript checking, and `just check` pass.
- Verified expansion, internal scrolling, edit persistence, Escape focus restoration, and mobile layout in Chromium against local Vite.
- [Updated desktop and mobile screenshots](https://github.com/macro-inc/macro/pull/6955#issuecomment-5875495074).
- [CI passed on `5b93ff4b11`](https://github.com/macro-inc/macro/actions/runs/36490744364), including the full test suite and build. Preview deployment passed.
- `16c8c7215f` drops the earlier hide-while-queued rule: the changes-ready card follows the changeset only. `agent-changes` + `block-agent/ui` tests (111) and biome pass.



<div><a href="https://cursor.com/agents/bc-f0874b39-8aa0-463b-8c70-9db80a8429cc?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-f0874b39-8aa0-463b-8c70-9db80a8429cc&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
