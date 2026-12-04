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
source: enriched
---

# fix(calendar): write provider events without their NUL characters

[#11515](https://github.com/macro-inc/macro/pull/11515), merged 2026-11-19.

## Symptom

An Outlook calendar could stop progressing when one provider event kept failing on every retry.

## Root cause

The PostgreSQL upsert passed provider text and JSON containing U+0000 into types that reject it.

## Fix

Before writing, `calendar_events/src/outbound/pg.rs` calls the new NUL cleanup helper on event text and raw JSON. It leaves event identifiers intact so retry refers to the same event.

## How it was found

_not recorded_

## Prevention

`calendar_events/src/outbound/pg/test/nul_characters.rs` covers provider events carrying NULs in the upsert.

## Prior art

None found.
