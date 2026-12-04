---
pr: 1280
title: "fix(email): Scrolling issue"
date: 2026-02-03
area: "email"
crates: []
paths:
  - "js/app/packages/queries/email/thread.ts"
severity: user-facing
source: backfilled
---

# fix(email): Scrolling issue

[#1280](https://github.com/macro-inc/macro/pull/1280), merged 2026-02-03.

## Symptom

When marking an email thread as seen, the email view would unexpectedly reset its scroll position back to the top. This made for a frustrating user experience when reading through longer email threads.

## Root cause

The `threadSeenOnMutate` function was updating the thread messages cache and invalidating it on success. This triggered React Suspense boundaries, causing the email view component to unmount and remount, which reset the scroll position.

## Fix

Removed the thread messages cache updates and invalidation since the `is_read` property isn't actually used in the email view—it's only needed for the soup/list view. Now we only update the soup queries optimistically, avoiding the Suspense trigger entirely.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
