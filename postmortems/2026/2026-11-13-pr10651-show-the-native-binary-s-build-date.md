---
pr: 10651
title: "fix(settings): show the native binary's build date"
date: 2026-11-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/features/settings/NativeAppInfo.tsx"
  - "apps/web/src/features/settings/app-build.test.ts"
  - "apps/web/src/features/settings/app-build.ts"
  - "apps/web/tauri/src-tauri/build.rs"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(settings): show the native binary's build date

[#10651](https://github.com/macro-inc/macro/pull/10651), merged 2026-11-13.

## Symptom

Settings Build date changed after an over-the-air bundle update even though the native binary had not changed.

## Root cause

`NativeAppInfo` used the JavaScript build date for the native build label.

## Fix

Embed the native compile timestamp from `tauri/src-tauri/build.rs` and expose it through `get_native_build_time`. Read it independently of the active bundle date in `NativeAppInfo.tsx`.

## How it was found

_not recorded_

## Prevention

`app-build.test.ts` covers the native timestamp and binaries that lack the command.

## Prior art

None found.
