---
pr: 8205
title: "fix(hotkeys): ignore keyless key events and scope duplicate-token warning"
date: 2026-10-18
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/hotkeys.test.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(hotkeys): ignore keyless key events and scope duplicate-token warning

[#8205](https://github.com/macro-inc/macro/pull/8205), merged 2026-10-18.

## Symptom

Browser autofill produced hotkey exceptions, and legitimate registrations in different scopes logged duplicate-token warnings.

## Root cause

Key normalization expected a string on all trusted keyboard events. The duplicate check compared registrations across the global token map.

## Fix

Ignore non-string keys in `apps/web/src/lib/core/hotkey/hotkeys.ts` and limit duplicate checks to the registration's own scope. This lets unrelated scopes share tokens.

## How it was found

Production telemetry showed key normalization errors and repeated duplicate-token warnings.

## Prevention

Test keyless events and scope-local duplicate checks in `apps/web/src/lib/core/hotkey/hotkeys.test.ts`.

## Prior art

None found.
