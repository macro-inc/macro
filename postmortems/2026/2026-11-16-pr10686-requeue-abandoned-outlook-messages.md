---
pr: 10686
title: "fix(email): requeue abandoned Outlook messages"
date: 2026-11-16
area: "email"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261113112204_revive_abandoned_outlook_messages.down.sql"
  - "crates/macro_db_client/migrations/20261113112204_revive_abandoned_outlook_messages.up.sql"
severity: user-facing
source: enriched
---

# fix(email): requeue abandoned Outlook messages

[#10686](https://github.com/macro-inc/macro/pull/10686), merged 2026-11-16.

## Symptom

Previously abandoned Outlook messages remained stuck even after their decoding was fixed.

## Root cause

Failed reconciliation rows were parked indefinitely, and claims only pick rows whose scheduled availability is due.

## Fix

Add `20261113112204_revive_abandoned_outlook_messages.up.sql` to make parked rows in the active sync generation available again. Leave old generations untouched and use a no-op down migration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#10685](https://github.com/macro-inc/macro/pull/10685): Fixed decoding for messages with missing sender or recipient addresses.
