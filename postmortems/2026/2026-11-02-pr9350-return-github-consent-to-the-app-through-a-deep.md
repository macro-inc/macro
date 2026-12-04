---
pr: 9350
title: "fix(desktop): return GitHub consent to the app through a deep link"
date: 2026-11-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/GitHub.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/lib/core/auth/authorize-github.test.ts"
  - "apps/web/src/lib/core/auth/authorize-github.ts"
  - "apps/web/src/lib/tauri/navigation.test.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
severity: user-facing
source: enriched
---

# fix(desktop): return GitHub consent to the app through a deep link

[#9350](https://github.com/macro-inc/macro/pull/9350), merged 2026-11-02.

## Symptom

Desktop GitHub consent could finish successfully but land on a connection-refused page, while Integrations still showed the old connection state.

## Root cause

`authorize-github.ts` used the private webview origin as the browser return URL. The app window's visibility did not change on return, so the visibility-based status refresh did not fire.

## Fix

The desktop flow uses an app-owned callback handled by native navigation and refreshes GitHub status on return. `GitHub.tsx` and `integrations-view.tsx` also refresh on window focus.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/auth/authorize-github.test.ts` and `apps/web/src/lib/tauri/navigation.test.ts` cover the desktop callback flow.

## Prior art

- [#9291](https://github.com/macro-inc/macro/pull/9291): Related desktop integration consent work referenced by the PR.
