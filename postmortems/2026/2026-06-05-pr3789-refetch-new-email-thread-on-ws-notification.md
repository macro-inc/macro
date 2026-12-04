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
source: backfilled
---

# fix(email): refetch new email thread on WS notification

[#3789](https://github.com/macro-inc/macro/pull/3789), merged 2026-06-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When a `new_email` WS notification arrives for a thread not already in the soup cache, refetch it so brand-new threads show up in the inbox/email list without a manual refresh (previously the optimistic timestamp bump no-opped on uncached entities). Also normalizes the email `sortTs` epoch sentinel to `undefined` so a never-viewed thread sorts/displays by the active view's own column (updated/created/viewed) instead of being pinned to 1970.

Task: https://macro.com/app/task/019e947b-4f71-74e6-85a8-59802c7ab161

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/notification/tests/user-notifications.test.tsx`

## Prior art

_not recorded_
