---
pr: 8524
title: "fix(desktop): respect browser zoom hotkeys"
date: 2026-10-22
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/src/lib/tauri/zoom.test.ts"
  - "apps/web/src/lib/tauri/zoom.ts"
  - "apps/web/tauri/src-tauri/capabilities/desktop.json"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(desktop): respect browser zoom hotkeys

[#8524](https://github.com/macro-inc/macro/pull/8524), merged 2026-10-22.

## Symptom

The desktop app ignored the usual zoom-in, zoom-out, and reset keyboard shortcuts.

## Root cause

The app had no bindings or desktop zoom menu commands of its own, and the underlying
webview did not supply them on all desktop platforms.

## Fix

`apps/web/src/lib/tauri/zoom.ts` steps and persists zoom, and
`apps/web/src/components/app/Layout.tsx` registers the bindings in `RootFrame`. The
desktop Tauri capability grants permission to set webview zoom.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/tauri/zoom.test.ts` covers zoom steps and reset.

## Prior art

None found.
