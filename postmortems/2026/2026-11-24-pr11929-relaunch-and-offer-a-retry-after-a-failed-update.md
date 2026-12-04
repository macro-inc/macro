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
source: enriched
---

# fix(desktop): relaunch and offer a retry after a failed update install

[#11929](https://github.com/macro-inc/macro/pull/11929), merged 2026-11-24.

## Symptom

If Restart to update failed, the desktop app quit and stayed closed without telling the user that installation failed.

## Root cause

The restart path relaunched only after success, and the pending failure did not reach the update UI as launch state.

## Fix

Restart back into the installed version after a failed explicit update. Preserve the failed target in the native update snapshot and display download and retry states in the rail and Account settings.

## How it was found

_not recorded_

## Prevention

Add state and UI cases in `desktop_update/desktop/test.rs`, `desktop_update/state/test.rs` and `components/app/sidebar-next/app-update.test.ts`.

## Prior art

- [#11912](https://github.com/macro-inc/macro/pull/11912): Earlier telemetry for failed native installations.
