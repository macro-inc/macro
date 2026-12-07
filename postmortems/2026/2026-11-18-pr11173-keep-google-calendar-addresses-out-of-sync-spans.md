---
pr: 11173
title: "fix(calendar): keep Google calendar addresses out of sync spans and logs"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "gmail_emulator"
paths:
  - "Cargo.lock"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/Cargo.toml"
  - "crates/gmail_emulator/src/test/calendar/push.rs"
  - "crates/gmail_emulator/tests/calendar_spans.rs"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(calendar): keep Google calendar addresses out of sync spans and logs

[#11173](https://github.com/macro-inc/macro/pull/11173), merged 2026-11-18.

## Symptom

Calendar sync and write telemetry could record an account's email address.

## Root cause

Google provider calendar IDs were logged in spans and warnings, and formatted transport errors could include the request URL containing the same address.

## Fix

`calendar_events/src/outbound/google.rs` records the internal calendar ID, marks system calendars separately, and strips URLs from transport errors. `GoogleCalendarProvider::watch_calendar` takes the internal calendar ID for its span.

## How it was found

_not recorded_

## Prevention

`crates/gmail_emulator/tests/calendar_spans.rs` covers span and error redaction, and `crates/calendar_events/src/domain/service/test.rs` and `crates/gmail_emulator/src/test/calendar/push.rs` update watch coverage.

## Prior art

None found.
