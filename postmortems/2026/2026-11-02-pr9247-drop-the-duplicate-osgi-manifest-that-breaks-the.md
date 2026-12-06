---
pr: 9247
title: "fix(android): drop the duplicate OSGi manifest that breaks the APK merge"
date: 2026-11-02
area: "android"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/gen/android/app/build.gradle.kts"
severity: user-facing
source: enriched
---

# fix(android): drop the duplicate OSGi manifest that breaks the APK merge

[#9247](https://github.com/macro-inc/macro/pull/9247), merged 2026-11-02.

## Symptom

Android release builds failed during `mergeUniversalReleaseJavaResource` with a duplicate manifest error.

## Root cause

Two dependency JARs packaged the same versioned OSGi manifest, which Gradle refused to merge.

## Fix

`apps/web/tauri/src-tauri/gen/android/app/build.gradle.kts` excludes that specific manifest path from packaged resources. Other Java resources remain subject to the normal merge check.

## How it was found

Gradle identified the duplicate manifest and both input JARs in the release failure.

## Prevention

No new regression test added.

## Prior art

- [#9142](https://github.com/macro-inc/macro/pull/9142): Added the native call tracing dependencies after which release builds failed.
