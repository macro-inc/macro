---
pr: 3789
title: "fix(email): refetch new email thread on WS notification"
date: 2026-06-05
area: "email"
crates: []
paths:
  - "js/app/packages/queries/notification/tests/user-notifications.test.tsx"
  - "js/app/packages/queries/notification/user-notifications.ts"
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: enriched
---

# fix(email): refetch new email thread on WS notification

[#3789](https://github.com/macro-inc/macro/pull/3789), merged 2026-06-05.

## Symptom

A new email thread could remain absent from the inbox until refresh. Never-viewed email could sort or display as 1970.

## Root cause

In `user-notifications.ts`, notification handling bumped the timestamp only on a cached entity. The email list transformation treated an epoch `sortTs` sentinel as a real timestamp.

## Fix

Refetch the thread when the notification references an uncached entity, and retain the timestamp bump for cached items. Treat the epoch sentinel as undefined in `queries/soup/transform-utils.ts` so the view's timestamp column applies.

## How it was found

_not recorded_

## Prevention

Extend `queries/notification/tests/user-notifications.test.tsx` to cover fetching an uncached thread and skipping the timestamp bump when a cached entity has no creation timestamp.

## Prior art

- [#2238](https://github.com/macro-inc/macro/pull/2238): Introduced the email thread sort timestamp used by the list.
