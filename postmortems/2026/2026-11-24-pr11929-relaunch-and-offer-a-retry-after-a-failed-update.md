---
pr: 11929
title: "fix(desktop): relaunch and offer a retry after a failed update install"
date: 2026-11-24
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/biome.jsonc"
  - "apps/web/src/components/app/sidebar-next/app-update.test.ts"
  - "apps/web/src/components/app/sidebar-next/app-update.ts"
  - "apps/web/src/components/app/sidebar-next/update-button.tsx"
  - "apps/web/src/lib/i18n/locales/en/nav.ts"
  - "apps/web/src/lib/tauri/generated/native-update-status.ts"
  - "apps/web/src/lib/tauri/index.ts"
  - "apps/web/src/lib/tauri/native-updates.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop_update.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/test.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/state.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/state/test.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(desktop): relaunch and offer a retry after a failed update install

[#11929](https://github.com/macro-inc/macro/pull/11929), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

A failed **Restart to update** quit the desktop app and left it closed. To the person it looked like a crash, and nothing told them the update hadn't installed. The failure already reached telemetry (`install_failed`, #11912), but only once they reopened the app themselves.

Task: https://macro.com/app/task/01a209e9-3a0a-72ef-83a6-c61479c98908

## Fix

```
Restart to update ── install ──┬─ ok ─────► relaunch (new version)
                               └─ fails ──► relaunch (version still installed)
install on quit ── install ────┬─ ok ─────► exit
                               └─ fails ──► exit (the person asked to quit)

next launch: pending-install.json says install_failed
  ├─ telemetry: install_failed (unchanged)
  └─ status.failedInstallVersion = target
       Downloading → popover "Couldn't install the desktop app update", Downloading… (disabled)
       Ready       → popover reopens with Try again → restart_native_update
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/sidebar-next/app-update.test.ts`

## Prior art

_not recorded_
