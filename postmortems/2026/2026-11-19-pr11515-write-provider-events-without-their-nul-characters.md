---
pr: 11515
title: "fix(calendar): write provider events without their NUL characters"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/nul_characters.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/nul_characters.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): write provider events without their NUL characters

[#11515](https://github.com/macro-inc/macro/pull/11515), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Postgres text and `jsonb` cannot hold U+0000, so a provider event carrying one in its text or its raw payload failed its write on every retry. Because the Outlook sync retries the same event first, one such event held its whole calendar back. `upsert_event`, which every Google, Outlook and mutation write of an event goes through, now removes NUL characters from the event's text (decline messages included) and from every string and key of its raw payload, following the mail store's `email_db_client::parse::nul_characters`: identifiers are left alone, and one warning per event names the fields changed, never their values.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
