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
source: backfilled
---

# fix(desktop): return GitHub consent to the app through a deep link

[#9350](https://github.com/macro-inc/macro/pull/9350), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

GitHub linking from the desktop app used the webview's own address (`http://tauri.localhost/...`) as the return URL. Consent opens in the system browser, where that address doesn't resolve. The auth service links the account first and then redirects there, so the user saw a connection-refused page even though linking had succeeded. Settings → Integrations also never noticed the new connection when the user came back, because query focus refetches follow page visibility, and returning from the browser doesn't change it.

Part of #9291 (MACRO-4548). Email linking already returns through `macro:///inbox-link-callback` on desktop, and this PR doesn't change it.

## Fix

- `lib/core/auth/authorize-github.ts`: on desktop, open GitHub consent in the system browser with a `macro:///github-link-callback` return. The auth service's `is_allowed_original_url` already accepts the `macro` scheme, so no backend change is needed.
- `lib/tauri/navigation.ts`: the navigation bridge consumes that callback without changing the active route and refreshes the GitHub link status, the same way it handles the Pipedream callback.
- `features/settings/connections/integrations-view.tsx` and `features/settings/GitHub.tsx`: refetch connector, MCP and GitHub link status on window `focus`. The listener sits in the Integrations view rather than in the shared `useConnectionsModel`, so the Agents composer's add menu doesn't refetch on every window focus.
- `apps/web/AGENTS.md`: document both desktop consent callbacks and the focus refresh.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/auth/authorize-github.test.ts`
- `apps/web/src/lib/tauri/navigation.test.ts`

## Prior art

_not recorded_
