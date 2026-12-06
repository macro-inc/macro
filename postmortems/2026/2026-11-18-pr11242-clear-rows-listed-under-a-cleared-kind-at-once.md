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
source: enriched
---

# fix(notifications): clear rows listed under a cleared kind at once

[#11242](https://github.com/macro-inc/macro/pull/11242), merged 2026-11-18.

## Symptom

Clearing a notification kind could leave rows listed under that kind visible until the
server finished, including an open preview of such a row.

## Root cause

The client matched a clear against only the row's primary kind, while the server also
grouped rows under secondary kinds.

## Fix

`apps/web/src/lib/service-clients/service-storage/graphql/notification-inbox.graphql`
selects `alsoListedAs`. The inbox decoder carries the recognized kinds into the row, and
`core/inbox-clear.ts` and `inbox-filters.ts` match clears against all of them.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications-inbox/core/inbox-clear.test.ts` and
`inbox-filters.test.ts` cover rows listed under a cleared secondary kind.
`queries/decode.test.ts` updates decode coverage.

## Prior art

- [#11232](https://github.com/macro-inc/macro/pull/11232): Adds server-side secondary kinds for notification rows and clearing.
