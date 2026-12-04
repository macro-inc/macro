---
pr: 2673
title: "fix: notification stacking behavior"
date: 2026-04-20
area: "repo"
crates: []
paths:
  - "js/app/packages/notifications/notification-source.ts"
  - "js/app/packages/notifications/notification-stacking.ts"
  - "js/app/packages/notifications/tests/notification-stacking.test.ts"
severity: user-facing
source: enriched
---

# fix: notification stacking behavior

[#2673](https://github.com/macro-inc/macro/pull/2673), merged 2026-04-20.

## Symptom

Notifications for replies and mentions in the same channel thread could appear in separate stacks.

## Root cause

`notification-stacking.ts` derived a thread ID from the first notification only and only recognized the reply tag.

## Fix

Find thread IDs across both replies and mentions. Group thread mentions with replies and absorb the original send when the thread has activity, keeping mentions on root messages separate.

## How it was found

_not recorded_

## Prevention

Added root-send and mention grouping cases to `notifications/tests/notification-stacking.test.ts`.

## Prior art

None found.
