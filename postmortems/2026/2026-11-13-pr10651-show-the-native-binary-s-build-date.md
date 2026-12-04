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
source: backfilled
---

# fix(settings): show the native binary's build date

[#10651](https://github.com/macro-inc/macro/pull/10651), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The native app's Settings page shows a **Build date**. It came from the
running JavaScript's build time, so every OTA bundle update moved it forward
even though the installed binary had not changed. It should date the binary.

## Fix

- `tauri/src-tauri/build.rs` records the compile time as
  `MACRO_NATIVE_BUILD_TIME_MS`. The script reruns whenever the frontend bundle
  manifest changes, which every release build rewrites, so release binaries
  (including the Nix and CEF builds) carry their own compile time.
- A new `get_native_build_time` command returns it, registered for desktop,
  iOS and Android, and listed in `native-commands.json`.
- Settings (`NativeAppInfo`) shows that as Build date; Bundle date still shows
  the active OTA bundle. Binaries older than the command can only receive this
  code through OTA, so they show Build date as not available rather than a
  wrong date, until the native app is updated.
- `docs/agent-guide/settings.md` describes the new meaning.
- Native release numbers bumped for the new command (iOS 2.0.19 build 200,
  Android versionCode 23) with `--no-min`: both native build floors stay
  where they are, because older binaries handle the missing command.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/app-build.test.ts`

## Prior art

_not recorded_
