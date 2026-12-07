---
pr: 4024
title: "fix(calls): dismiss call widget stops ring"
date: 2026-06-11
area: "calls"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/active-call-widget.tsx"
  - "js/app/packages/channel/Call/CallStartedNotifier.tsx"
  - "js/app/packages/channel/Call/index.ts"
severity: user-facing
source: enriched
---

# fix(calls): dismiss call widget stops ring

[#4024](https://github.com/macro-inc/macro/pull/4024), merged 2026-06-11.

## Symptom

Dismissing the active-call widget could leave the call ringing.

## Root cause

The sidebar dismiss handler did not call `stopCallRinger`, and the ringer loop did not track a stop callback for the active sound.

## Fix

Export and call `stopCallRinger` from the sidebar widget. Track the current sound in `CallStartedNotifier.tsx` so stopping the ringer also stops audio already playing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
