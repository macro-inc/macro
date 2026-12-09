---
pr: 415
title: "fix: can't mark shared document as done"
date: 2025-12-02
area: "repo"
crates: []
paths:
  - "js/app/packages/notifications/notification-helpers.ts"
severity: user-facing
source: enriched
---

# fix: can't mark shared document as done

[#415](https://github.com/macro-inc/macro/pull/415), merged 2025-12-02.

## Symptom

A shared document could not be marked done.

## Root cause

The callback in `entityHasUnreadNotifications` computed whether a notification matched the entity and was unread, but its block body did not return the result.

## Fix

`notification-helpers.ts` returns the predicate result. The helper can now identify unread notifications for the target entity.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
