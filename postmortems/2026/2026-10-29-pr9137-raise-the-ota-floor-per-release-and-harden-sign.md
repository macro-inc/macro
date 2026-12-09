---
pr: 9137
title: "fix(android): raise the OTA floor per release and harden sign-out wipes"
date: 2026-10-29
area: "android"
crates:
  - "web"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/justfile"
  - "apps/web/scripts/android-release.test.ts"
  - "apps/web/scripts/android-release.ts"
  - "apps/web/scripts/android-version-check.mjs"
  - "apps/web/scripts/android-version-check.test.ts"
  - "apps/web/src/lib/core/auth/clear-composer-storage.test.ts"
  - "apps/web/src/lib/core/auth/clear-composer-storage.ts"
  - "apps/web/src/lib/graphql-cache/lifecycle.test.ts"
  - "apps/web/src/lib/graphql-cache/lifecycle.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "docs/development/android.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/android_native_check.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: user-facing
source: enriched
---

# fix(android): raise the OTA floor per release and harden sign-out wipes

[#9137](https://github.com/macro-inc/macro/pull/9137), merged 2026-10-29.

## Symptom

Android installs could be offered OTA bundles below the intended native compatibility floor. Signing out without an active cache host could leave cache data and queued mutations on disk.

## Root cause

Android version bumps did not update the minimum build. Cache clearing relied on a registered storage host.

## Fix

The release scripts raise and validate the Android minimum build and support an explicit keep-floor option. `graphql-cache/lifecycle.ts` clears persisted storage even without a host, and sign-out also clears composer storage.

## How it was found

_not recorded_

## Prevention

`scripts/android-release.test.ts`, `android-version-check.test.ts`, `clear-composer-storage.test.ts`, and `graphql-cache/lifecycle.test.ts` cover version policy and cleanup.

## Prior art

None found.
