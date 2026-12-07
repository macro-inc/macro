---
pr: 7336
title: "fix(android): provision signing during release builds"
date: 2026-10-02
area: "android"
crates:
  - "web"
paths:
  - "apps/web/justfile"
  - "apps/web/scripts/android-launcher.test.ts"
  - "apps/web/scripts/android-release.test.ts"
  - "apps/web/scripts/android-release.ts"
  - "apps/web/scripts/android.sh"
  - "docs/ANDROID_DEVELOPMENT.md"
severity: user-facing
source: enriched
---

# fix(android): provision signing during release builds

[#7336](https://github.com/macro-inc/macro/pull/7336), merged 2026-10-02.

## Symptom

Local Android release builds failed with “Release builds require keystore.properties” unless signing was provisioned manually.

## Root cause

The release launcher started compilation without preparing a missing local signing configuration.

## Fix

Update `apps/web/scripts/android-release.ts` and the launcher to prepare missing signing before release builds. Reuse shared local signing and retain existing local or CI configuration when supplied.

## How it was found

_not recorded_

## Prevention

Add launcher and signing cases in `apps/web/scripts/android-launcher.test.ts` and `android-release.test.ts`.

## Prior art

None found.
