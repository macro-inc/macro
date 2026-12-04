---
pr: 8357
title: "fix(desktop): export frontend telemetry from desktop builds"
date: 2026-10-20
area: "desktop"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(desktop): export frontend telemetry from desktop builds

[#8357](https://github.com/macro-inc/macro/pull/8357), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Desktop bundles were built without `VITE_OTEL_EXPORTER_URL`, so the frontend recorded spans and logs but never exported them. Over 14 days Datadog shows desktop telemetry from only two users, while iOS, whose build script sets the URL, reports from 256.

## Fix

Default the desktop frontend derivation in `nix/tauri-desktop.nix` to the production OTLP proxy and `prod` environment, matching `apps/web/scripts/ios-native-env.sh`. Either value can be overridden from the environment with `--impure`. Export stays behind the `enable-browser-otel` PostHog flag.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
