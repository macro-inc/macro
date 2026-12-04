---
pr: 5508
title: "fix(soup): use google source kind in calendar grouping test"
date: 2026-08-07
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/src/outbound/pg_soup_repo/grouping/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): use google source kind in calendar grouping test

[#5508](https://github.com/macro-inc/macro/pull/5508), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #5506 — **main is still red**.

#5483 restricted `calendar_events.canonical_source_kind` to `'google'`. Two
soup tests still inserted `'email_ics'`; nextest cancels the run on the first
failure, so #5506 only surfaced the first one. This is the second:

```
FAIL soup::outbound::pg_soup_repo::grouping::test::tagged_calendar_event_participates_in_grouped_property_soup
```

`grep` confirms this is the **last** `email_ics` reference outside migrations
and `.sqlx`, so this should fully unblock main.

Same reasoning as #5506: the source kind is incidental to what the test covers
(a tagged calendar event participating in grouped property soup), `'google'` is
the only permitted value, and no `.sqlx` regeneration is needed — the offline
`check` job runs `cargo clippy --workspace --all-features` without
`--all-targets`/`--tests`, so test-only queries never compile offline.

cc a teammate

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
