---
pr: 8666
title: "fix(calendar): read the GraphQL calendar feed from the primary"
date: 2026-10-23
area: "calendar"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): read the GraphQL calendar feed from the primary

[#8666](https://github.com/macro-inc/macro/pull/8666), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

On dev, accepting a join request from the open event details left the details at "1 attendee" although the server had already written the new guest and logged the change. It was not the details panel: the panel follows the calendar's occurrence data and refreshes once that data carries the change. The data never got it in time.

Dev reads calendars through the browser's GraphQL calendar cache. After any calendar write, the server sends a `refresh_calendar` poke as the write commits, and the accept itself also runs one `calendarChanges` delta. Both deltas read the **read replica**, and dev's replica lagged badly on October 23 (Datadog `aws.rds.replica_lag`: 65 s at 20:20, 71 s and 180 s at 20:24–25, one 1849 s sample at 20:16). A delta that runs before the replica has the commit comes back empty. The watermark stays where it was, and nothing asks again until some unrelated later poke.

Reproduced on dev with a throwaway event, gabtest3 asking to join and Gab accepting from the open details:

```
20:47:21.247  primary commits change-log seq 394 (the event, now with gabtest3)
20:47:21.260  accept returns
20:47:21–24   accept's own delta    since 390 -> 390, no events   (replica behind)
20:47:24–25   poke's delta          since 390 -> 390, no events
20:47:26–30   next poke's delta     since 390 -> 390, no events
20:48:10      delta from an unrelated later poke reaches 395, with the event
20:48:13      details show "2 attendees" (52 s after the accept)
```

The same run showed a freshly created event missing from the grid for over two minutes: the primary had seq 385 at 20:42:45, and deltas at 20:43:19 and 20:43:25 still returned 384. In a tab whose cache had not started in time, so it read REST, the same accept showed "2 attendees" 0.4 s after the response, because the REST calendar routes already read the primary. Production reads REST today, so this hits dev now and would hit production once `enable-graphql-calendar` rolls out (the production replica lags 5–28 s during US hours).

## Fix

- `services/document_storage_service/src/server.rs`: the GraphQL calendar read context (occurrence ranges, calendar list, watermark and `calendarChanges`) is built on the primary pool instead of `readonly_db`. Precedent: the REST calendar routes in the same file already read the primary, and GraphQL calendar mutations already answer from the primary "so it reads the state its write committed".
- Ranges move together with the delta on purpose. A range page records the watermark it read and lowers the stored one to it, and it rewrites the records it returns. A replica page committed after a primary delta would therefore put older rows back and wait for some later poke to fix them.
- `services/document_storage_service/AGENTS.md`: a gotcha next to the existing Soup replica note, so the feed is not moved back to the replica.

No web change: `useRespondToCalendarJoinRequestMutation` already runs the delta and invalidates the occurrence queries, and the details popover and phone drawer both refresh from the page's events once the cache holds the change (2.4 s after the delta in the run above, 0.4 s on the phone drawer once its delta carried the change).

Load: for users with the flag, GraphQL calendar reads replace REST calendar reads that already hit the primary. A poke costs one keyed change-log read instead of a refetch of every mounted viewport, and ranges fetch only uncovered weeks, so the primary does less calendar work than on the REST path.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
