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
source: enriched
---

# fix(mark-done): keep the keyboard where it was after the notice's Undo

[#13130](https://github.com/macro-inc/macro/pull/13130), merged 2026-12-02.

## Symptom

Clicking Undo in a Marked as done toast could leave focus on the page and make split hotkeys stop responding.

## Root cause

The mouse press focused the toast button, which disappeared when the action closed the notice.

## Fix

Use the `ToastAction.keepFocus` option to prevent mouse-down from moving focus. Enable it on the shared marked-done notice and the direct Mail completion notices.

## How it was found

_not recorded_

## Prevention

Add focus coverage in `features/next-soup/actions/marked-done-notice.test.tsx` and `lib/core/component/Toast/Toast.test.tsx`.

## Prior art

- [#12859](https://github.com/macro-inc/macro/pull/12859): Earlier work on the shared marked-done notice.
