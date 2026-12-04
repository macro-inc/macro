---
pr: 1612
title: "fix(toasts): Overwrite if recent, instead of dismissing"
date: 2026-02-20
area: "toasts"
crates: []
paths:
  - "js/app/packages/core/component/Toast/Toast.tsx"
severity: user-facing
source: enriched
---

# fix(toasts): Overwrite if recent, instead of dismissing

[#1612](https://github.com/macro-inc/macro/pull/1612), merged 2026-02-20.

## Symptom

Repeating an action within the toast throttle window could leave the earlier feedback on screen without refreshing it.

## Root cause

`wasRecentlyShown` returned a Boolean that the success, failure, and alert helpers used to suppress matching toasts.

## Fix

`Toast.tsx` stores the displayed toast ID and uses `dismissIfRecent` to remove the matching toast inside the throttle window. Each helper then creates a fresh toast.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
