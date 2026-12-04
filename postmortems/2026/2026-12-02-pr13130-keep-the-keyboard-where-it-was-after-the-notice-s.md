---
pr: 13130
title: "fix(mark-done): keep the keyboard where it was after the notice's Undo"
date: 2026-12-02
area: "mark-done"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/next-soup/actions/marked-done-notice.test.tsx"
  - "apps/web/src/features/next-soup/actions/marked-done-notice.ts"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
severity: user-facing
source: backfilled
---

# fix(mark-done): keep the keyboard where it was after the notice's Undo

[#13130](https://github.com/macro-inc/macro/pull/13130), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking Undo on the "Marked as done" notice moved the keyboard onto its button, and the notice then closed under it, so focus fell to the page and no split answered keys until the next click, while Cmd+Z left the keyboard where it was. Toast actions now take `keepFocus`, which keeps a mouse press from taking the keyboard, and the "Marked as done" notice and Mail's direct mark-done and not-done fallback notice set it on Undo, so Undo hands the keyboard on as Cmd+Z does: it stays in the split that had it, or goes to the restored item when the done came from there and its split is active. The other notices with an Undo button (Trash, sender rules, routines, database revert, Undo send) take the keyboard the same way and can opt in; Trash's keyboard handling is left to its own fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/marked-done-notice.test.tsx`
- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_
