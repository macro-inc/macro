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
source: enriched
---

# fix(desktop): end a desktop update in one restart

[#12082](https://github.com/macro-inc/macro/pull/12082), merged 2026-11-25.

## Symptom

After restarting for a desktop update, the app could promptly ask for another restart to apply the web bundle.

## Root cause

Startup rejected the older saved bundle and could discard a pending bundle, leaving the embedded bundle to download the deployed version again.

## Fix

Stage the deployed bundle during desktop restart preparation and prefer a valid newer pending download at startup. Avoid automatic reload while a restart is preparing and discard a pending bundle when its offer is withdrawn.

## How it was found

Startup telemetry showed around 24 of 68 observed desktop update launches soon restarted again.

## Prevention

Added staging and restart coverage in `lib/tauri/stage-bundle.test.ts` and `native-updates.test.ts`.

## Prior art

None found.
