---
pr: 11958
title: "fix(calendar): drop events deleted elsewhere when the delta fails"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/fake-calendar-cache.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/mutations.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): drop events deleted elsewhere when the delta fails

[#11958](https://github.com/macro-inc/macro/pull/11958), merged 2026-11-24.

## Symptom

A booking canceled elsewhere could remain in the host's calendar grid and upcoming events until reload.

## Root cause

Viewport invalidation waited for the GraphQL delta, and a failed delta left covered cache data eligible as current despite the change notification.

## Fix

Treat the change notice as evidence that a viewport cache may be stale. Refresh viewports independently of the delta and let calendar range reads use the server while cached data catches up.

## How it was found

A development booking change reached the host tab as gateway refresh messages but failed to appear while delta reads were failing.

## Prevention

Add delta and invalidation coverage in `calendar/graphql/tests/sync-controller.test.ts` and `invalidation.test.ts`, plus viewport fallback tests.

## Prior art

- [#11666](https://github.com/macro-inc/macro/pull/11666): Added REST fallback when calendar cache reads cannot answer.
- [#11717](https://github.com/macro-inc/macro/pull/11717): Earlier viewport fix for events during cache catch-up.
