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
source: backfilled
---

# fix(android): drop the duplicate OSGi manifest that breaks the APK merge

[#9247](https://github.com/macro-inc/macro/pull/9247), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Android release builds from `main` fail for every target since the native call tracing change (#9142):

```
> Task :app:mergeUniversalReleaseJavaResource FAILED
2 files found with path 'META-INF/versions/9/OSGI-INF/MANIFEST.MF' from inputs:
 - jspecify-1.0.0.jar
 - opentelemetry-exporter-common-1.67.0.jar
```

Both libraries ship the same OSGi module manifest, and Gradle refuses to package duplicate Java resources.

Part of MACRO-4347.

## Fix

- `apps/web/tauri/src-tauri/gen/android/app/build.gradle.kts`: exclude `META-INF/versions/9/OSGI-INF/MANIFEST.MF` from packaged resources. Android never reads OSGi metadata, so dropping it changes nothing at runtime; the OpenTelemetry classes are still packaged. Excluding just this path, not `pickFirst` or a wildcard over `META-INF`, keeps any future real conflict visible.
- Labelled `skip-android-update`: the change only affects packaging, so it neither needs a new versionCode nor raises the native build floor.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
