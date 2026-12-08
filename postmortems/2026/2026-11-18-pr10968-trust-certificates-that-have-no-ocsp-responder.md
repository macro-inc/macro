---
pr: 10968
title: "fix(android): trust certificates that have no OCSP responder"
date: 2026-11-18
area: "android"
crates:
  - "web"
paths:
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/gen/android/app/build.gradle.kts"
  - "apps/web/tauri/src-tauri/gen/android/app/rustls-verifier.gradle.kts"
  - "apps/web/tauri/src-tauri/gen/android/app/src/debug/res/xml/network_security_config.xml"
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/AndroidManifest.xml"
  - "apps/web/tauri/src-tauri/gen/android/gradle/verification-metadata.xml"
  - "apps/web/tauri/src-tauri/src/android_tls.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "docs/development/android.md"
severity: user-facing
source: enriched
---

# fix(android): trust certificates that have no OCSP responder

[#10968](https://github.com/macro-inc/macro/pull/10968), merged 2026-11-18.

## Symptom

Android native requests could reject valid certificates that lacked an OCSP responder URL. Canvas loading failed when it depended on one of those requests.

## Root cause

The Android certificate verifier treated the absent responder as a revocation failure.

## Fix

Upgrade `rustls-platform-verifier` and JNI in `apps/web/tauri/src-tauri/Cargo.toml`. Update the Android initialization and Gradle integration to use the new verifier while retaining certificate validation.

## How it was found

TLS logs reported a revoked certificate and identified the absent OCSP responder.

## Prevention

No new regression test added.

## Prior art

None found.
