---
pr: 4135
title: "fix(ios): virtual keyboard state fallback"
date: 2026-06-16
area: "ios"
crates: []
paths:
  - "js/app/packages/app/component/useAppSquishHandlers.ts"
severity: user-facing
source: enriched
---

# fix(ios): virtual keyboard state fallback

[#4135](https://github.com/macro-inc/macro/pull/4135), merged 2026-06-16.

## Symptom

The mobile app's virtual-keyboard state could remain active after the editable element lost focus.

## Root cause

`useAppSquishHandlers.ts` had focus polling scoped to its browser handling, leaving native keyboard state dependent on native events.

## Fix

`js/app/packages/app/component/useAppSquishHandlers.ts` extracts active-element polling and uses it in the native path as a fallback. Losing the editable element resets keyboard state and stops polling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2488](https://github.com/macro-inc/macro/pull/2488): Earlier fix to focus and keyboard visibility tracking in the same handler.
- [#4073](https://github.com/macro-inc/macro/pull/4073): Earlier tightening of the mobile web keyboard layout handler.
