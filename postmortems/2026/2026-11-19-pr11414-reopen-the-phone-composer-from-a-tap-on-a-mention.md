---
pr: 11414
title: "fix(channels): reopen the phone composer from a tap on a mention"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/CollapsedInput.tsx"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/long-mention.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(channels): reopen the phone composer from a tap on a mention

[#11414](https://github.com/macro-inc/macro/pull/11414), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

On phones the channel composer collapses into a one-line pill when it loses focus. With a long `@` mention of a document or task in the draft, no tap on the pill's draft reopened the composer.

The pill's draft preview is a button that focuses the editor. Its draft renders inside a `pointer-events-none` wrapper so links and mentions can't take that tap. Document and task mention chips set `pointer-events-auto` on themselves, though, and their click handlers call `stopPropagation()`. A tap on a chip landed on the chip and never reached the button. A long mention fills the whole line, so every tap on the draft hit it.

Task: https://macro.com/app/task/01a1f10d-bced-78b5-9c36-59e998c6b607

## Fix

- `CollapsedInput`: turn pointer events off on every descendant of the draft preview, with `!important` so a chip can't turn them back on (`**:pointer-events-none!`). A tap anywhere on the draft now opens the composer and focuses the editor inside the tap. The pill renders only on phones (`isMobile()`), so the desktop and tablet composers don't change. Document discussion's collapsed composer uses the same component and gets the same fix.
- A tap on a chip in the pill opens the composer, as the existing comment there intends. Chips in sent messages and in the open editor still open their item.
- A new backend-free phone regression in the channel Input browser suite (`long-mention.browser.e2e.ts`, `draft.html?collapsible`) pastes a link to a long-named document, dismisses the keyboard, and taps the chip and the text before it. It fails on the chip tap without the fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/features/channel/Input/browser-test/long-mention.browser.e2e.ts`

## Prior art

_not recorded_
