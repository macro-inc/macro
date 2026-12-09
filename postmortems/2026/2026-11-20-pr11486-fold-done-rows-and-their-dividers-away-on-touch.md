---
pr: 11486
title: "fix(mobile): fold done rows and their dividers away on touch"
date: 2026-11-20
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/SwipableRow.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/InboxListEntity.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/playwright.config.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.browser.e2e.ts"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.html"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test/signal-swipe-done.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/swipe-done.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/swipe-done.html"
  - "apps/web/src/features/notifications-inbox/browser-test/swipe-done.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(mobile): fold done rows and their dividers away on touch

[#11486](https://github.com/macro-inc/macro/pull/11486), merged 2026-11-20.

## Symptom

On touch, done rows could leave dividers behind, briefly show their contents again, or vanish before the fold animation.

## Root cause

`HomeList` drew dividers outside the folding area. `SwipableRow` reset swipe state during collapse, and unified Notifications removed rows before running a fold.

## Fix

`SwipableRow.tsx` keeps swipe state through collapse and supports expanding retained rows. `HomeList.tsx` moves dividers into the folding content, and the unified feed folds a row before hiding it.

## How it was found

_not recorded_

## Prevention

`signal-swipe-done.browser.e2e.ts` and the unified Notifications `swipe-done.browser.e2e.ts` check the touch dismissal animation.

## Prior art

None found.
