---
pr: 1944
title: "Fix sidebar toggle hotkey when editor input is focused"
date: 2026-03-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.test.ts"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
severity: user-facing
source: enriched
---

# Fix sidebar toggle hotkey when editor input is focused

[#1944](https://github.com/macro-inc/macro/pull/1944), merged 2026-03-13.

## Symptom

Pressing Cmd+. while a Markdown editor or editable input had focus did not toggle the sidebar.

## Root cause

The global sidebar shortcut in `sidebar.tsx` did not opt in to running with an input focused.

## Fix

Extract `registerSidebarHotkeys` and set `runWithInputFocused` on Cmd+.. The handler still reads the current slim state before passing it to `onOpenChange`.

## How it was found

_not recorded_

## Prevention

`js/app/packages/app/component/app-sidebar/sidebar.test.ts` checks the input-focus opt-in and the toggle handler's use of current slim state.

## Prior art

None found.
