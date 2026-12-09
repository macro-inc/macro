---
pr: 5539
title: "fix: open MCP connection auth in the system browser on native apps"
date: 2026-08-10
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Integrations.tsx"
  - "apps/web/src/features/setup/useConnectorConnect.ts"
severity: user-facing
source: enriched
---

# fix: open MCP connection auth in the system browser on native apps

[#5539](https://github.com/macro-inc/macro/pull/5539), merged 2026-08-10.

## Symptom

Tapping Connect for an MCP integration on iOS could leave the user in Settings without opening authorization.

## Root cause

Settings and onboarding used a new-window flow that the Tauri WebView could silently drop.

## Fix

`Integrations.tsx` opens authorization through `openExternalUrl` so Tauri can hand it to the system browser. `useConnectorConnect.ts` uses the same path in Tauri and keeps the web popup flow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
