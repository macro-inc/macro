---
pr: 1280
title: "fix(email): Scrolling issue"
date: 2026-02-03
area: "email"
crates: []
paths:
  - "js/app/packages/queries/email/thread.ts"
severity: user-facing
source: enriched
---

# fix(email): Scrolling issue

[#1280](https://github.com/macro-inc/macro/pull/1280), merged 2026-02-03.

## Symptom

Marking an email thread as seen reset its scroll position to the top.

## Root cause

`threadSeenOnMutate` in `queries/email/thread.ts` updated the thread-message cache, and the success callback invalidated it. This triggered Suspense and remounted the email view.

## Fix

The seen mutation keeps the optimistic list update and removes the thread-message cache update and success invalidation. The email view does not need the cached read flag, so it can remain mounted when the flag changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#770](https://github.com/macro-inc/macro/pull/770): Earlier email scroll resets involving Suspense.
