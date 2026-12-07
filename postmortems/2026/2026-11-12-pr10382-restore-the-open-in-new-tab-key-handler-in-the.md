---
pr: 10382
title: "fix(command): restore the open-in-new-tab key handler in the command menu"
date: 2026-11-12
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/act-on-current-selection.test.ts"
  - "apps/web/src/features/command/act-on-current-selection.ts"
severity: user-facing
source: enriched
---

# fix(command): restore the open-in-new-tab key handler in the command menu

[#10382](https://github.com/macro-inc/macro/pull/10382), merged 2026-11-12.

## Symptom

The web app failed type checking on the command menu's open-in-new-tab handler.

## Root cause

In `CommandMenu.tsx`, the handler called the removed `runWhenCurrent` helper.

## Fix

Use `actOnCurrentSelection` for open, new split, and new tab. It flushes the debounced query before reading and acting on the highlighted result.

## How it was found

_not recorded_

## Prevention

Test actions within the query debounce in `apps/web/src/features/command/act-on-current-selection.test.ts`.

## Prior art

None found.
