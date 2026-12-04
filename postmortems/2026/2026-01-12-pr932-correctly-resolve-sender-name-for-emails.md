---
pr: 932
title: "fix(notifications): correctly resolve sender name for emails"
date: 2026-01-12
area: "notifications"
crates: []
paths:
  - "js/app/packages/core/component/NotificationRenderer.tsx"
  - "js/app/packages/notifications/notification-preview.ts"
  - "js/app/packages/notifications/notification-resolvers.ts"
  - "js/app/packages/notifications/tests/notification-preview.test.ts"
  - "js/app/vitest.config.ts"
severity: user-facing
source: backfilled
---

# fix(notifications): correctly resolve sender name for emails

[#932](https://github.com/macro-inc/macro/pull/932), merged 2026-01-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes browser notifications for new emails showing sender as "Someone".

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/notifications/tests/notification-preview.test.ts`

## Prior art

_not recorded_
