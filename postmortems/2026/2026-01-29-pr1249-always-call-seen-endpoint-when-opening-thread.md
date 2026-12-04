---
pr: 1249
title: "fix(email-service): Always call /seen endpoint when opening thread"
date: 2026-01-29
area: "email-service"
crates: []
paths:
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
severity: user-facing
source: enriched
---

# fix(email-service): Always call /seen endpoint when opening thread

[#1249](https://github.com/macro-inc/macro/pull/1249), merged 2026-01-29.

## Symptom

Reopening a seen email thread did not update its last-viewed timestamp.

## Root cause

`EmailDebouncedReadMarker` skipped the mutation when the cached first page had `is_read` set.

## Fix

Remove the cached read check in `DebouncedNotificationReadMarker.tsx`. The debounced callback now calls the seen endpoint for every open so it can record `last_viewed`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#770](https://github.com/macro-inc/macro/pull/770): It guarded the same mark-seen mutation for already-read threads.
