---
pr: 4073
title: "fix(mobile web): tighten up the app squish handler"
date: 2026-06-15
area: "mobile web"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
severity: user-facing
source: enriched
---

# fix(mobile web): tighten up the app squish handler

[#4073](https://github.com/macro-inc/macro/pull/4073), merged 2026-06-15.

## Symptom

The app could enter or retain its mobile keyboard layout when the virtual keyboard was absent.

## Root cause

`useAppSquishHandlers.ts` could interpret a viewport change as keyboard activity without prior input focus and lacked a fallback check on mobile web.

## Fix

`useAppSquishHandlers` requires a preceding `focusin` before treating a viewport change as keyboard activity. While the keyboard signal is true on mobile web, it polls once per second to confirm that an input still has focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3349](https://github.com/macro-inc/macro/pull/3349): Earlier fix for a spurious virtual keyboard signal.
