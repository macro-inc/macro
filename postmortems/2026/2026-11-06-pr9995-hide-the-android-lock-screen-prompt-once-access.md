---
pr: 9995
title: "fix(calls): hide the Android lock-screen prompt once access is granted"
date: 2026-11-06
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/FullScreenCallPrompt.tsx"
  - "apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx"
  - "docs/agent-guide/calls.md"
  - "docs/development/android.md"
severity: user-facing
source: enriched
---

# fix(calls): hide the Android lock-screen prompt once access is granted

[#9995](https://github.com/macro-inc/macro/pull/9995), merged 2026-11-06.

## Symptom

On Android 14 and later, the lock-screen calls prompt stayed visible after the user granted full-screen notification access.

## Root cause

`FullScreenCallPrompt.tsx` rechecked access on window focus, which the Android WebView did not emit on returning from system settings.

## Fix

The prompt rechecks on a visible `visibilitychange` event and disappears if access is granted. Its trace distinguishes mount and resume checks.

## How it was found

Production traces showed one check per session. An emulator recorded visibility events without a corresponding window focus event.

## Prevention

`apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx` tests returning from settings with and without a grant.

## Prior art

None found.
