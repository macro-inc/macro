---
pr: 11362
title: "fix(settings): hide Options on teammates' machines the viewer can't change"
date: 2026-11-18
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/runtime-sharing/browser-test/share.browser.e2e.ts"
  - "apps/web/src/features/settings/components/runtime-options.tsx"
  - "apps/web/src/features/settings/components/teammate-runtimes-section.test.tsx"
  - "apps/web/src/features/settings/components/teammate-runtimes-section.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): hide Options on teammates' machines the viewer can't change

[#11362](https://github.com/macro-inc/macro/pull/11362), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In Settings → Machines → Teammates' machines, every row showed an Options button whose only item, "Don't ask before acting", is disabled for anyone but the machine's owner ("Only the owner can change this."). A menu with nothing to change is noise.

## Fix

- `runtime-options.tsx`: extract the existing owner check from `createBypassControl` into `canChangeRuntimeOptions`, so the menu item and the button share one permission.
- `teammate-runtimes-section.tsx`: render Options on a teammate row only when `canChangeRuntimeOptions` holds; rows the viewer can't change show no button.
- Tests: a unit test (a `user`-access row has no Options, an `owner`-access row keeps it), and the runtime-sharing browser suite now checks the teammate row has no Options.

Your own machines and Macro computers already render Options only for owners, so nothing changes there.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/runtime-sharing/browser-test/share.browser.e2e.ts`
- `apps/web/src/features/settings/components/teammate-runtimes-section.test.tsx`

## Prior art

_not recorded_
