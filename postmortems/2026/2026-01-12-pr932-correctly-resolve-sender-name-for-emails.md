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
source: enriched
---

# fix(notifications): correctly resolve sender name for emails

[#932](https://github.com/macro-inc/macro/pull/932), merged 2026-01-12.

## Symptom

Browser notifications for new email displayed the sender as “Someone.”

## Root cause

The new-email extractor in `notifications/notification-preview.ts` used only the metadata sender. `DefaultUserNameResolver` and `NotificationRenderer` lacked an address fallback when display-name lookup returned no name.

## Fix

Prefer `senderId`, with the metadata sender as fallback. Update `notification-resolvers.ts` and `NotificationRenderer.tsx` to fall back to an address derived from the actor ID.

## How it was found

_not recorded_

## Prevention

Add sender precedence and fallback tests in `notifications/tests/notification-preview.test.ts` and register the notifications test project in `js/app/vitest.config.ts`.

## Prior art

None found.
