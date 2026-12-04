---
pr: 11717
title: "fix(calendar): keep a just-created event visible while the calendar cache catches up"
date: 2026-11-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep a just-created event visible while the calendar cache catches up

[#11717](https://github.com/macro-inc/macro/pull/11717), merged 2026-11-21.

## Symptom

A newly created Outlook event could disappear from the week grid and Upcoming events before returning later.

## Root cause

A cache-owner handoff prevented startup delta sync, while a REST fallback showed the new event. Once readable again, the cache served its older covered range before catching up.

## Fix

`readiness.ts` tracks REST answers, and `sync-controller.ts` uses them to determine whether cache state has caught up. `range.ts` and `viewport.ts` prevent an older cache response from replacing the newer viewport.

## How it was found

Development logs showed an owner-handoff timeout followed by a stale cached week while the server event row still existed.

## Prevention

Calendar `sync-controller.test.ts`, `viewport.test.ts`, and `cache-fallback.test.tsx` cover the fallback and catch-up paths.

## Prior art

- [#11666](https://github.com/macro-inc/macro/pull/11666): Added REST fallback when the calendar cache could not answer.
