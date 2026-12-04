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
source: backfilled
---

# fix(android): trust certificates that have no OCSP responder

[#10968](https://github.com/macro-inc/macro/pull/10968), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The Android app's native HTTP client (reqwest + rustls-platform-verifier) rejected every certificate that lists no OCSP responder:

```
WARN  certificate was revoked: java.security.cert.CertPathValidatorException: Certificate does not specify OCSP responder
ERROR failed to verify TLS certificate: invalid peer certificate: Revoked
      at rustls-platform-verifier-0.6.2/src/verification/android.rs
```

Let's Encrypt, Google Trust Services and SSL.com no longer put OCSP URLs in new certificates, so every request to a Cloudflare-hosted service failed. Canvases didn't open on Android because the sync service check failed. Android falls back to the CA's revocation list (CRL), but most CAs serve it over plain HTTP, which the app's network policy blocked. Upstream issue: rustls/rustls-platform-verifier#221, fixed in 0.7.1 with Android companion 0.2.0.

Task: https://macro.com/app/task/01a1d6a0-72f4-72d5-8337-6c751c52f109

## Fix

The 0.2.0 AAR ships a `network_security_config` (merged into the app manifest) that allows plain HTTP to the CAs' CRL hosts only. Android's PKIX checker can then fetch the CRL when a certificate has no OCSP URL. Valid certificates pass, and revoked ones are still caught through the CRL.

```
release: library config   cleartext off, except ~370 CA CRL hosts
debug:   app override     cleartext on (dev server, local services)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
