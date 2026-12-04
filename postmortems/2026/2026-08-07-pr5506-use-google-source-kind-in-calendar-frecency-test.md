---
pr: 5506
title: "fix(soup): use google source kind in calendar frecency test"
date: 2026-08-07
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/calendar_event/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): use google source kind in calendar frecency test

[#5506](https://github.com/macro-inc/macro/pull/5506), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

#5483 added `20260806202039_drop_email_ics_calendar_sources.up.sql`, which
tightened the constraint to:

```sql
ADD CONSTRAINT calendar_events_canonical_source_kind_check
    CHECK (canonical_source_kind = 'google');
```

but left this test inserting `'email_ics'`. Because CI builds the PR *merge*
commit, **every PR targeting main now fails**:

```
FAIL soup::outbound::pg_soup_repo::calendar_event::test::frecency_fallback_keeps_calendar_events_with_aggregates
Error: new row for relation "calendar_events" violates check constraint
       "calendar_events_canonical_source_kind_check"
```

That fails `test` → `Cloud Storage Status Check`, a required check, so main is
currently unmergeable for everyone.

## Fix

One-word test fix: `'email_ics'` → `'google'` in
`crates/soup/src/outbound/pg_soup_repo/calendar_event/test.rs`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
