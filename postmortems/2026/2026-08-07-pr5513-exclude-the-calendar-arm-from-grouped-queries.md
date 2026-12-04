---
pr: 5513
title: "fix(soup): exclude the calendar arm from grouped queries when its filter is impossible"
date: 2026-08-07
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): exclude the calendar arm from grouped queries when its filter is impossible

[#5513](https://github.com/macro-inc/macro/pull/5513), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

#5505 added a NIL calendar id to `QUERY_FILTERS_BASE` so calendar events stay scoped out, which means **every** Soup query now sends `calf: {l: {id: NIL_UUID}}`.

The grouped builder was the one leg with no impossible-filter gate — `document_filter_is_impossible`, `chat_filter_is_impossible` and `project_filter_is_impossible` all exist, calendar had no counterpart. So the arm stayed in the union and reached `calendar_event::push_filter`.

That filter uses `push_bind`. `dynamic.rs` contains no other `push_bind` call — it writes `$1`..`$10` by hand and binds them positionally (`.bind(user_id)`, `.bind(sort_method)`, …). `QueryBuilder`'s own placeholder counter starts at 1 regardless, so the calendar id emitted `event.id = $1`, colliding with the user id. Postgres saw `$1` used as both uuid and text and rejected the statement:

```
ERROR: operator does not exist: text = uuid at character 144
```

Character 144 is `WHERE cp.user_id = $1`.

Non-grouped views are unaffected: they run calendar events as a separate standalone query whose builder owns all its binds, so nothing collides. That's why Files and Mail kept loading while Tasks broke.

## Fix

Adds `calendar_event_filter_is_impossible`, mirroring the three that already exist, and gates `include_calendar_events` on it. The NIL exclusion now drops the arm instead of reaching `push_filter`.

The bind-numbering hazard itself is documented at the call site rather than fixed. Doing it properly means rendering the filter at `$11+` the way `entity_type_bind` already does for `$10`, which is a wider change than this regression warrants — and no grouped view carries a real calendar filter today, so it is unreachable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
