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
source: enriched
---

# fix(settings): hide Options on teammates' machines the viewer can't change

[#11362](https://github.com/macro-inc/macro/pull/11362), merged 2026-11-18.

## Symptom

Machine rows in Settings showed an Options button even when all its actions were disabled for the viewer.

## Root cause

The owner check only controlled the bypass option inside the menu.

## Fix

Share `canChangeRuntimeOptions` between the bypass control and the Options button. Render the button only for owners in `teammate-runtimes-section.tsx`.

## How it was found

_not recorded_

## Prevention

Added owner visibility coverage in `teammate-runtimes-section.test.tsx`.

## Prior art

None found.
