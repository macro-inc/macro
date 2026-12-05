---
pr: 1377
title: "fix(notifications): fix preview access"
date: 2026-02-06
area: "notifications"
crates: []
paths:
  - "js/app/packages/notifications/notification-resolvers.ts"
  - "js/app/packages/queries/preview/index.ts"
  - "js/app/packages/queries/preview/preview.ts"
severity: user-facing
source: enriched
---

# fix(notifications): fix preview access

[#1377](https://github.com/macro-inc/macro/pull/1377), merged 2026-02-06.

## Symptom

Notification name and block resolution could fail when fetching item previews.

## Root cause

The notification resolvers in `js/app/packages/notifications/notification-resolvers.ts` called the reactive `useItemPreview` query without a query client.

## Fix

Use the imperative `getItemPreview` fetch inside the existing timeout. Guard missing and inaccessible results before reading each preview.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1375](https://github.com/macro-inc/macro/pull/1375): fixed query selection in the item preview code.
