---
pr: 8357
title: "fix(desktop): export frontend telemetry from desktop builds"
date: 2026-10-20
area: "desktop"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): export frontend telemetry from desktop builds

[#8357](https://github.com/macro-inc/macro/pull/8357), merged 2026-10-20.

## Symptom

Desktop frontend spans and logs were recorded but not exported. Monitoring had almost no desktop telemetry compared with iOS.

## Root cause

The desktop frontend derivation left `VITE_OTEL_EXPORTER_URL` unset.

## Fix

`nix/tauri-desktop.nix` defaults the exporter URL to the production proxy and sets the telemetry environment. It accepts impure overrides and still uses the browser telemetry feature gate.

## How it was found

A 14-day telemetry comparison showed desktop reports from two users and iOS reports from 256.

## Prevention

No new regression test added.

## Prior art

None found.
