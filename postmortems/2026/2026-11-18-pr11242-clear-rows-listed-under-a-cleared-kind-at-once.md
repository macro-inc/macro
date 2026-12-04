---
pr: 11242
title: "fix(notifications): clear rows listed under a cleared kind at once"
date: 2026-11-18
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.tsx"
  - "apps/web/src/features/notifications-inbox/core/inbox-clear.test.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-clear.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-filters.test.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-filters.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-row.test.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-row.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-date-headers.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-telemetry.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/row-actions.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/decode.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.test.ts"
  - "apps/web/src/features/notifications-inbox/tests/wire.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/notification-inbox.graphql"
severity: user-facing
source: backfilled
---

# fix(notifications): clear rows listed under a cleared kind at once

[#11242](https://github.com/macro-inc/macro/pull/11242), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A clear of a kind takes every row the server lists under it (#11232), such as a thread whose reply mentions you when you clear mentions, but the inbox matched rows by their own kind only: those rows stayed on screen until the server's clear landed, stayed visible on other devices while it ran, and an open preview of one stayed open. The inbox now reads each row's `alsoListedAs` kinds and matches a clear against all of them. It selects a field #11232 adds, so it merges only after #11232 has deployed to dev and production; a server without the field rejects the whole inbox query.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/browser-test/group-chat-rows.tsx`
- `apps/web/src/features/notifications-inbox/core/inbox-clear.test.ts`
- `apps/web/src/features/notifications-inbox/core/inbox-filters.test.ts`
- `apps/web/src/features/notifications-inbox/core/inbox-row.test.ts`
- `apps/web/src/features/notifications-inbox/open-notification-in-split.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/describe-row.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-date-headers.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/inbox-telemetry.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/row-actions.test.ts`
- `apps/web/src/features/notifications-inbox/queries/decode.test.ts`
- `apps/web/src/features/notifications-inbox/queries/notification-inbox-groups.test.ts`
- `apps/web/src/features/notifications-inbox/queries/notification-inbox-source.test.ts`
- `apps/web/src/features/notifications-inbox/tests/wire.ts`

## Prior art

_not recorded_
