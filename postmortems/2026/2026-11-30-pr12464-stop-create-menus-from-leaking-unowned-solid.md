---
pr: 12464
title: "fix(desktop): stop create menus from leaking unowned Solid computations"
date: 2026-11-30
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Button.test.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/view-shell/ViewCreateButton.test.tsx"
  - "apps/web/src/components/view-shell/ViewCreateButton.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): stop create menus from leaking unowned Solid computations

[#12464](https://github.com/macro-inc/macro/pull/12464), merged 2026-11-30.

## Symptom

Opening or closing a view's New menu could log Solid warnings about computations created outside a root.

## Root cause

Conditional JSX tooltip and disabled props created memos when event handlers read them outside a component owner.

## Fix

`ViewCreateButton.tsx` supplies a plain tooltip accessor. `Button.tsx` memoizes its unavailable state under the component owner before handlers use it.

## How it was found

The warning was reproduced in the native Linux app.

## Prevention

`Button.test.tsx` and `ViewCreateButton.test.tsx` cover event-handler reads without unowned computations.

## Prior art

None found.
