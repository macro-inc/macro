---
pr: 2626
title: "fix deadlock in ios dev mode"
date: 2026-04-16
area: "unknown"
crates: []
paths:
  - "js/app/AGENTS.md"
  - "js/app/packages/core/heic/service.ts"
severity: user-facing
source: enriched
---

# fix deadlock in ios dev mode

[#2626](https://github.com/macro-inc/macro/pull/2626), merged 2026-04-16.

## Symptom

On the iOS Simulator in dev mode, app JavaScript stopped running and Safari Web Inspector failed to show a usable session.

## Root cause

Eager creation of an ES module worker from the custom `tauri://` scheme could deadlock the WebKit module loader.

## Fix

Expose `heicConversionService` through a lazy proxy in `service.ts`. The worker is constructed on first use, which defers the blocking operation during startup.

## How it was found

_not recorded_

## Prevention

`js/app/AGENTS.md` records the first-use construction invariant for iOS workers and documents how to diagnose a WebContent stall.

## Prior art

None found.
