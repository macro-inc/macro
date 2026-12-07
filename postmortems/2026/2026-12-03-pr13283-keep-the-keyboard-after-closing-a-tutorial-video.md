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
source: enriched
---

# fix(tutorials): keep the keyboard after closing a tutorial video or dismissing a tutorial

[#13283](https://github.com/macro-inc/macro/pull/13283), merged 2026-12-03.

## Symptom

Closing a tutorial video or dismissing an entry from the keyboard could leave list and calendar shortcuts inactive.

## Root cause

The video dialog had no registered trigger to restore focus to, and dismissal could unmount the focused tutorial entry.

## Fix

Remember the invoking control and restore it in `onCloseAutoFocus`. On keyboard dismissal, move focus to the adjacent tutorial or the view's keyboard target.

## How it was found

_not recorded_

## Prevention

Cover close and dismissal in `apps/web/src/features/video-tutorials/browser-test/tutorial-focus.browser.e2e.ts`.

## Prior art

None found.
