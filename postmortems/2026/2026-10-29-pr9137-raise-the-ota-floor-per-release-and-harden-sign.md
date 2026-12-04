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
source: backfilled
---

# fix(android): raise the OTA floor per release and harden sign-out wipes

[#9137](https://github.com/macro-inc/macro/pull/9137), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Part of the Android offline recovery and OTA work (MACRO-4347).

- **Android OTA floor.** `apps/web/min-native-build.json` has stayed at `android: 1` because `just android-bump` only incremented the versionCode. Production bundles therefore advertise every shared JS update to every Android install, including installs that lack the native commands the update calls.
- **Sign-out isolation.** Sign-out wiped the normalized GraphQL cache only through a registered cache host. When no host existed that session (cache disabled, startup failed, or not yet started), the persisted database and its mutation queue survived. Queued mutations are claimed without an identity check, so the next account could replay the previous account's writes. Task and routine composer drafts also survived sign-out.

## Fix

- `just android-bump` raises the Android floor to the new versionCode, like `just ios-bump` does for iOS. `just android-bump --no-min` keeps the floor for a release older installs don't need.
- `android-version-check.mjs` (run by the Android Native Check and the Play release preconditions) accepts only those two floors when the Android native code changed.
- A PR without Android native changes releases nothing, so it may raise the floor only as far as the base branch's versionCode, a version that already passed the gate.
- A `skip-android-update` PR never reaches Google Play, so the Native Check now runs `android-version-check.mjs --skip-release` for it and refuses a floor raised above the base's. Without these two checks, the next production deploy could prompt older installs to update to a version that was never published. Lowering the floor stays allowed.
- `clearRegisteredCaches` rotates the cache scope when no storage-backed host is registered (none at all, or only the storage-free no-op host). The native cache physically replaces its database when the scope changes, so the next open starts empty with no queued writes; the browser opens a new OPFS database, as it already does after a failed wipe. Email outbox stores are keyed separately and are unaffected.
- `clearComposerStorage` also removes `task-composer-draft*` and `routine-composer-draft`.

```
native change PR ── android-update ──▶ floor = new versionCode, or unchanged
                └─ skip-android-update ─▶ floor <= base floor
web-only PR ──────────────────────────▶ floor <= base versionCode (or unchanged)
```

The floor stays at 1 until the first Android release made with the new bump.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/android-release.test.ts`
- `apps/web/scripts/android-version-check.test.ts`
- `apps/web/src/lib/core/auth/clear-composer-storage.test.ts`
- `apps/web/src/lib/graphql-cache/lifecycle.test.ts`

## Prior art

_not recorded_
