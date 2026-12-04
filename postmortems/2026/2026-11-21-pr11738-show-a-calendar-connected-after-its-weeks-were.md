---
pr: 11738
title: "fix(calendar): show a calendar connected after its weeks were cached"
date: 2026-11-21
area: "calendar"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "apps/web/tests/email-e2e/full-stack-calendar.spec.ts"
  - "crates/client/cache-core/src/calendar/test.rs"
  - "crates/client/cache-core/src/calendar/watermark.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): show a calendar connected after its weeks were cached

[#11738](https://github.com/macro-inc/macro/pull/11738), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

A user with no inbox who opens the calendar (or just uses the app: the background backfill runs for every signed-in user) gets about a year of weeks cached with an empty change-log watermark. After they connect a calendar, those weeks stay empty. The delta sync returned early on an empty watermark, and the server answers an empty `since` with its watermark and no reset, so nothing ever brought the cached weeks forward.

A second path leads to the same symptom. A page fetched after an inbox appears (a new week, the backfill) merged the new link into the stored watermark at its current sequence. Weeks cached earlier never received that inbox's earlier events, because deltas started past them. This can also happen to a user who adds a second inbox, if a page lands before the first delta after connecting.

Reproduced on main with a new full-stack e2e test. A user with no inbox opens the day view and waits for the backfill to finish, with every page at watermark `[]`. Then they connect a Google calendar with an event today. The calendar account is ready and the event stored, but the open day never shows it.

## Fix

Rows cached before a link was visible hold none of its changes, so the cache must start over once that link appears. The server already has this rule: `changes_since` resets a client whose `since` lacks a visible link ("that link's data predates its log, so replaying the log cannot reproduce it"). The fix makes the client reach that rule in both cases, rather than replaying the new link's log from seq 0.

```
empty watermark (no inbox when weeks were cached)
  delta ─► calendarChanges(since: []) ─► server watermark lists a link? ─► reset ─► visible weeks refetch

stored watermark, new inbox appears
  page merge ─► link not adopted ─► next delta omits it ─► server: resetRequired ─► reset
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts`
- `apps/web/tests/email-e2e/full-stack-calendar.spec.ts`

## Prior art

_not recorded_
