---
pr: 8596
title: "fix(ios): prompt installs older than 2.0.11 to update from the App Store"
date: 2026-10-23
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/min-native-build.json"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(ios): prompt installs older than 2.0.11 to update from the App Store

[#8596](https://github.com/macro-inc/macro/pull/8596), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

iOS 2.0.11 (build 190) has been live on the App Store since 2026-10-22, but installed apps never showed the "Update Macro App required" dialog with the App Store link.

The dialog only fires when the update endpoint answers `native_update_required`, which happens when the prod bundle manifest's `minNativeBuilds.ios` is above the device's `CFBundleVersion`. Prod currently serves `ios: 185`:

```
GET /auth/update/bundle/ios/aarch64?native_build=184  -> native_update_required (minNativeBuild 185)
GET /auth/update/bundle/ios/aarch64?native_build=189  -> update (normal OTA bundle, no prompt)
```

#8386 had raised the floor to 190, then reset it to 185 in 2027d0aa5d when it removed the native email-queue commands that made older builds incompatible. #8114 (2.0.10 / 189) never raised it. So no installed build has been below the floor.

## Fix

- `apps/web/min-native-build.json`: raise `ios` to 190. Once this merges and prod deploys (`just build-prod` reads the floor into the bundle manifest), builds 186–189 get `native_update_required` instead of OTA bundles, so the dialog shows and they stop receiving web updates until they install 2.0.11. Android stays at 1.
- `docs/architecture/email.md`: replace the rollout note that said to keep the floor at 185 and that 2.0.11 was still held for release.

This doesn't touch `apps/web/tauri`, so the iOS Native Check gate doesn't require a release.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
