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
source: enriched
---

# fix(drive): let Enter on a pane control do what a click does

[#13252](https://github.com/macro-inc/macro/pull/13252), merged 2026-12-03.

## Symptom

Pressing Enter on a focused Drive control could open the highlighted file instead of
activating the control.

## Root cause

The list's pane-scoped Enter handler yielded only for marked controls. Ordinary buttons
and links beside the list could still fall through to file open.

## Fix

`apps/web/src/features/drive-view/drive-list-activation.ts` makes Enter and Shift+Enter
respect focused controls outside file rows. `views/drive-list.tsx` also moves keyboard
focus into the grid on list movement, including when the cursor is at a boundary.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/drive-view/browser-test/list-enter.browser.e2e.ts` exercises real
pane and row controls across keyboard and pointer navigation.

## Prior art

- [#13243](https://github.com/macro-inc/macro/pull/13243): Adds the earlier exception for Drive tutorial controls.
