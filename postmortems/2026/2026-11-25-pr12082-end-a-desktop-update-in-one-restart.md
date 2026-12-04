---
pr: 12082
title: "fix(desktop): end a desktop update in one restart"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/src/lib/tauri/native-updates.test.ts"
  - "apps/web/src/lib/tauri/native-updates.ts"
  - "apps/web/src/lib/tauri/stage-bundle.test.ts"
  - "apps/web/src/lib/tauri/stage-bundle.ts"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/staged_download_test.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(desktop): end a desktop update in one restart

[#12082](https://github.com/macro-inc/macro/pull/12082), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

After a desktop app update, the first launch on the new version usually asks for a second restart. A desktop release embeds the web bundle from its release commit, which is older than the deployed one. So the new launch:

1. rejects the saved bundle the old app ran (`older_than_embedded`), which also deleted any downloaded-but-unapplied bundle;
2. runs the embedded bundle;
3. downloads the deployed bundle and shows "Update ready";
4. reloads when the user clicks it, which is the second restart.

In the last 30 days, about 24 of 68 desktop update launches with startup telemetry (~35%) restarted again within minutes. In most of those the user clicked Update 6–150 s after launch (`native_webview_started` grouped by native launch).

Task: https://macro.com/app/task/01a20fbf-1a2b-70b7-9dec-7e5e180b1fc7

## Fix

```
old app: Restart to update
  ├─ saves flush ─────────────┐
  └─ bundle check + download ─┤ (≤ 10 s, restart goes ahead either way)
                              ▼
                 install native update, relaunch
new app startup: saved bundle rejected / older
  └─ pending download kept ──► applied before the first document loads
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/tauri/native-updates.test.ts`
- `apps/web/src/lib/tauri/stage-bundle.test.ts`
- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/staged_download_test.rs`

## Prior art

_not recorded_
