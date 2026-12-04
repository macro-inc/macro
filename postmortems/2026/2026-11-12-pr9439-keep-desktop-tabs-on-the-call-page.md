---
pr: 9439
title: "fix(calls): keep desktop tabs on the call page"
date: 2026-11-12
area: "calls"
crates:
  - "sdk-mcp"
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/DesktopTabsController.tsx"
  - "apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts"
  - "apps/web/src/routes/shells.tsx"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
severity: user-facing
source: backfilled
---

# fix(calls): keep desktop tabs on the call page

[#9439](https://github.com/macro-inc/macro/pull/9439), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The call page (`/app/meet/...`) renders in its own shell, outside the app shell that owns the desktop tab manager. Entering a call unmounted the manager, so the title bar's tab strip went empty.

## Fix

- The meeting shell mounts `DesktopTabsController` over the router with a no-splits host, so tabs stay visible and usable during a call. Switching tabs leaves the call running in the background, the same as Back to Macro.
- A tab owner clears the global manager only if it is still the current one, so a shell switch cannot unset the next owner's tabs.
- Adds a tab-manager test for the shell swap and updates the navigation agent guide.

MACRO-01a1a1eb-fd46-7328-97e4-52d55e630d1c

Macro agent session: https://macro.com/app/agent/0eb7c0a4-54f4-52cc-91ec-969988452ac3

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts`

## Prior art

_not recorded_
