---
pr: 11305
title: "fix(desktop): load only the app's own origins in the native webviews"
date: 2026-11-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/pipedream/connect-ui.ts"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/test.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
severity: user-facing
source: backfilled
---

# fix(desktop): load only the app's own origins in the native webviews

[#11305](https://github.com/macro-inc/macro/pull/11305), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The native webviews load only the app's own origins; the Pipedream Connect page now opens in the system browser.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tauri/navigation_plugin/src/tests.rs`

## Prior art

_not recorded_
