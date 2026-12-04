---
pr: 13283
title: "fix(tutorials): keep the keyboard after closing a tutorial video or dismissing a tutorial"
date: 2026-12-03
area: "tutorials"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/video-tutorials/browser-test/playwright.config.ts"
  - "apps/web/src/features/video-tutorials/browser-test/stubs/channels.ts"
  - "apps/web/src/features/video-tutorials/browser-test/stubs/user-context.ts"
  - "apps/web/src/features/video-tutorials/browser-test/tutorial-focus.browser.e2e.ts"
  - "apps/web/src/features/video-tutorials/browser-test/tutorial-focus.html"
  - "apps/web/src/features/video-tutorials/browser-test/tutorial-focus.tsx"
  - "apps/web/src/features/video-tutorials/browser-test/vite.config.ts"
  - "apps/web/src/features/video-tutorials/components/TutorialEntries.tsx"
  - "apps/web/src/features/video-tutorials/components/TutorialVideoDialog.tsx"
  - "apps/web/src/features/video-tutorials/primitives/tutorial-keyboard.ts"
  - "apps/web/src/features/video-tutorials/views/BlockTutorial.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(tutorials): keep the keyboard after closing a tutorial video or dismissing a tutorial

[#13283](https://github.com/macro-inc/macro/pull/13283), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Closing the video** (Escape, its X, or the backdrop) puts the keyboard back on the entry that opened it: the row's play button, the pill, or the sidebar item. The video dialog has no Kobalte trigger, so its own close focus had nothing to return to. The entry records the button that opened it and focuses it from `onCloseAutoFocus`, the same fix other trigger-less dialogs use. When the support link closed the dialog, or focus already moved to something outside it, the keyboard is left where it went.
- **A keyboard Dismiss** moves the keyboard to the next tutorial in the same sidebar group (or the one before it, after the last). With none left, it goes to the list beside the entry, the one that takes the keyboard in Drive, Home, Tasks and Chat. With no such list (Calendar, the Calls and Companies Soup views, the Agents pill), it goes to the nearest focusable element around the entry, which takes the view's keys: the Soup view (as `restoreSoupFocus` focuses it), or the pane, whose split scope holds keys such as Calendar's. The choice lives in `primitives/tutorial-keyboard.ts`, and entries carry `data-tutorial-entry` so it can find their roots and siblings.
- **A mouse Dismiss** leaves the keyboard where it was: the Dismiss button cancels `mousedown`, as a toast's close button does, so clicking it doesn't take focus away from a list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/video-tutorials/browser-test/playwright.config.ts`
- `apps/web/src/features/video-tutorials/browser-test/stubs/channels.ts`
- `apps/web/src/features/video-tutorials/browser-test/stubs/user-context.ts`
- `apps/web/src/features/video-tutorials/browser-test/tutorial-focus.browser.e2e.ts`
- `apps/web/src/features/video-tutorials/browser-test/tutorial-focus.html`
- `apps/web/src/features/video-tutorials/browser-test/tutorial-focus.tsx`
- `apps/web/src/features/video-tutorials/browser-test/vite.config.ts`

## Prior art

_not recorded_
