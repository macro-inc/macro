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
source: enriched
---

# fix(calls): keep desktop tabs on the call page

[#9439](https://github.com/macro-inc/macro/pull/9439), merged 2026-11-12.

## Symptom

Entering a call could empty the desktop title bar's tab strip.

## Root cause

The meeting shell was outside the app shell that owned the global desktop tab manager.

## Fix

`shells.tsx` mounts `DesktopTabsController` around the meeting router with a no-splits host. `DesktopTabsController.tsx` only clears the global manager if it still owns it.

## How it was found

_not recorded_

## Prevention

`tab-layout/tests/tab-manager.test.ts` covers desktop tab ownership during a shell swap.

## Prior art

None found.
