---
pr: 7814
title: "fix(dynamic-ui): wrap soup list notifications as accessors"
date: 2026-10-09
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/widgets/List.test.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/entity/tests/filter.test.ts"
  - "apps/web/src/features/entity/utils/filter.test.ts"
  - "apps/web/src/features/entity/utils/filter.ts"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): wrap soup list notifications as accessors

[#7814](https://github.com/macro-inc/macro/pull/7814), merged 2026-10-09.

## Symptom

An agent dashboard with a list could show “Failed to render view” while the text reply still appeared.

## Root cause

Dynamic UI rows received notification arrays from GraphQL, but the unread check called `entity.notifications` as a function. The list passed an asserted type without adapting the value.

## Fix

Wrap list widget entities with `withEntityNotifications` in `features/dynamic-ui/widgets/List.tsx`. Update `unreadFilterFn` to accept arrays and accessors, and keep its early return for mailbox-unread email.

## How it was found

Web app logs recorded TypeErrors calling `notifications` on the dynamic UI surface.

## Prevention

Add widget adaptation and unread filter coverage in `List.test.tsx`, `features/entity/tests/filter.test.ts`, and `features/entity/utils/filter.test.ts`.

## Prior art

None found.
