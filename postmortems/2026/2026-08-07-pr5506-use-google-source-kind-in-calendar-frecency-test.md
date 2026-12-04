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
source: enriched
---

# fix(soup): use google source kind in calendar frecency test

[#5506](https://github.com/macro-inc/macro/pull/5506), merged 2026-08-07.

## Symptom

Cloud Storage CI failed when the calendar frecency fallback test inserted a prohibited source kind.

## Root cause

The fixture in `pg_soup_repo/calendar_event/test.rs` still inserted `email_ics` after the database constraint allowed only `google`.

## Fix

Use `google` in `frecency_fallback_keeps_calendar_events_with_aggregates`. The fixture satisfies the constraint while preserving the aggregate fallback scenario.

## How it was found

CI reported a violation of `calendar_events_canonical_source_kind_check` in the frecency test.

## Prevention

Update the fixture inside `crates/soup/src/outbound/pg_soup_repo/calendar_event/test.rs`.

## Prior art

- [#5483](https://github.com/macro-inc/macro/pull/5483): Dropped email calendar sources and tightened the source-kind constraint.
