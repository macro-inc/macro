---
pr: 9273
title: "fix(auth): keep native sign-in alive through app update reloads"
date: 2026-11-04
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/min-native-build.json"
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/core/auth/native-auth.test.ts"
  - "apps/web/src/lib/core/auth/native-auth.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.test.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/reload_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/gen/apple/NotificationServiceExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
severity: user-facing
source: backfilled
---

# fix(auth): keep native sign-in alive through app update reloads

[#9273](https://github.com/macro-inc/macro/pull/9273), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

A native sign-in could finish at the identity provider and still leave the person on the login screen. The auth sheet runs an ephemeral session, so every retry repeats the password and two-step codes, which reads as an endless sign-in loop.

The page reloads into a finished OTA bundle whenever it goes hidden. Switching to Messages or Gmail for a code hides the page while the sheet is still open. The reload drops the JavaScript awaiting `plugin:auth|authenticate`, the sheet's result has no other way back, and the session code is never redeemed.

Sign-in is unusually exposed because a stale bundle finishes downloading in the first seconds after launch, which is exactly when a signed-out user is in the sheet. Production telemetry confirms the mechanism: over the past four days, every iOS reload on the login route was an update reload dispatched while the page was hidden, none with a WebContent termination.

## Fix

```
before                                  after
tap Google: sheet opens                 tap Google: sheet opens, hold taken
leave for a code: page hidden           leave for a code: page hidden
  perform_update reloads the page         perform_update skipped
return: foreground handler                return: foreground handler
  would reload here too                     apply_update answers Held
finish: result goes to a dead page      finish: page redeems the code, hold released
back on the login screen                next hide or foreground applies the bundle
```

`holdAutomaticReload` already means "a reload would cut this off" for calls, uploads and imports, so the sheet takes the same hold rather than adding a second mechanism. The hold has to reach native code because the mobile foreground handler applies completed bundles without asking the page.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/auth/native-auth.test.ts`
- `apps/web/src/lib/core/util/reloadForNewerBuild.test.ts`
- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/reload_test.rs`

## Prior art

_not recorded_
