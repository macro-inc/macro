---
pr: 11151
title: "fix(calendar): stop rebuilding a Google calendar on every poll"
date: 2026-11-17
area: "calendar"
crates:
  - "calendar_events"
  - "email_e2e"
paths:
  - ".sqlx/query-a20bf5603b5e86aacc5062199c50de3687d0644113c469908482b204335ca9fb.json"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test/source_access.rs"
  - "crates/email_e2e/tests/calendar_sync.rs"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop rebuilding a Google calendar on every poll

[#11151](https://github.com/macro-inc/macro/pull/11151), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A Google calendar can lose its sync token at the start of every sync round
and be read in full every time, though each round commits a fresh token.
In production one calendar did this on every poll, about every five
minutes, for at least 30 days: around 8,000 full reads, all logged as
`plan: FullSnapshot, had_sync_token: false`. Each round's trace shows the
snapshot committing and the job completing, and the next round starting with
no token again.

The token is cleared by `upsert_google_calendar` when it decides the
calendar needs re-verification for team sharing (`needs_verification` in
`upsert_calendar_tx`): the calendar was never certified, its access role
changed, or any stored source carries a role other than the calendar's. A
full snapshot cannot always clear that last condition. When the stored copy
of an event differs from the one Google returns and is newer (a higher
sequence, or the same sequence and a later `updated`), the freshness guard
in `persist_source` keeps the stored copy and its role, by design. The next
round finds the same mismatch, clears the token again, and the calendar is
rebuilt forever, without ever verifying that source.

## Fix

```
before: round N   clear token -> full snapshot (keeps the newer copy, old role) -> commit
        round N+1 same source still mismatched -> clear token -> full snapshot -> ...

after:  round N   clear token -> full snapshot (keeps the newer copy, old role) -> commit
        round N+1 mismatched source predates the commit -> keep token -> incremental
```

A mismatched source now forces a full snapshot only if it was written at or
after the calendar's last committed sync (`last_seen_at >= synced_at`).
Uncertified calendars and role changes still force one through the
certificate version and the role comparison, which the trigger on
`calendars` resets whenever sync state is cleared.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/calendar_sync.rs`

## Prior art

_not recorded_
