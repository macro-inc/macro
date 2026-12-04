---
pr: 13252
title: "fix(drive): let Enter on a pane control do what a click does"
date: 2026-12-03
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/drive-view/browser-test/list-enter.browser.e2e.ts"
  - "apps/web/src/features/drive-view/browser-test/list-enter.html"
  - "apps/web/src/features/drive-view/browser-test/list-enter.tsx"
  - "apps/web/src/features/drive-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/drive-view/browser-test/vite.config.ts"
  - "apps/web/src/features/drive-view/drive-list-activation.test.tsx"
  - "apps/web/src/features/drive-view/drive-list-activation.ts"
  - "apps/web/src/features/drive-view/views/drive-list.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: backfilled
---

# fix(drive): let Enter on a pane control do what a click does

[#13252](https://github.com/macro-inc/macro/pull/13252), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Drive's list now leaves Enter and Shift+Enter to a focused button or link unless it sits in a file row, the rule Mail, Agents and Notifications already apply through their activation predicates. In a row, the selection checkbox that a click left focused still leaves Enter to the list, so it opens the file as before. The arrow keys and j/k move focus into the grid, even at either end of the list where the highlight stays put, so clicking a tab and pressing Down then Enter opens the file the highlight lands on (a tab whose list holds one file included). Both rules live in `driveListKeyboard`, which the list and a new backend-free Playwright suite (`drive-view/browser-test`) share; the suite replaces the jsdom unit test that covered the earlier marker-only rule.

The alternative was marking each control `data-owns-enter`. That would touch about ten components, several of them shared (sidebar header, New, section toggles, folder tree, list dropdowns, search), and every control added to Drive later would lose Enter again until marked.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/browser-test/list-enter.browser.e2e.ts`
- `apps/web/src/features/drive-view/browser-test/list-enter.html`
- `apps/web/src/features/drive-view/browser-test/list-enter.tsx`
- `apps/web/src/features/drive-view/browser-test/playwright.config.ts`
- `apps/web/src/features/drive-view/browser-test/vite.config.ts`
- `apps/web/src/features/drive-view/drive-list-activation.test.tsx`

## Prior art

_not recorded_
