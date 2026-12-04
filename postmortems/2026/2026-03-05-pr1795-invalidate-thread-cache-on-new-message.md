---
pr: 1795
title: "fix(email): Invalidate thread cache on new message"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(email): Invalidate thread cache on new message

[#1795](https://github.com/macro-inc/macro/pull/1795), merged 2026-03-05.

## Symptom

Opening an email thread after a new-message notification could show cached messages without the new one.

## Root cause

In `soup-view.tsx`, `useSoupNotificationInvalidators` did not invalidate the thread messages query for the notification entity.

## Fix

Invalidate `emailKeys.threadMessages` using the notification's entity ID. Opening the thread can then fetch updated messages.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
