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
source: backfilled
---

# fix(calendar): keep Google calendar addresses out of sync spans and logs

[#11173](https://github.com/macro-inc/macro/pull/11173), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A primary Google calendar's id is its owner's email address, and the Google
Calendar adapter wrote it into telemetry in three ways:

- 10 sync and write spans (`sync_events`, `create_event`, `update_event`, …)
  and the "rejecting malformed changed Google Calendar series" warning
  recorded it as `provider_calendar_id`.
- The `watch_calendar` span recorded it as an instrumented argument.
- A transport error's message was `format!("{error:?}")` of the reqwest
  error, which includes the request URL with the address URL-encoded. That
  message reaches every span's `err` field on the sync path, the
  "isolating a failed Google Calendar" and watch warnings in
  `domain/service.rs`, and the calendar's stored `last_sync_error`.

The observability rule forbids personal data in spans and logs.

## Fix

- `crates/calendar_events/src/outbound/google.rs`: the 10 spans and the
  warning record Macro's `calendar_id`, as `import_event` already did.
  `sync_events` also records `system_calendar`, so Google's shared calendars
  (holidays, birthdays), which logs could only tell apart by their ids, stay
  distinguishable.
- `watch_calendar` takes Macro's `calendar_id` through the
  `GoogleCalendarProvider` port (service caller, test fakes and emulator
  tests updated). Its span records it and skips the provider id.
- `provider_transport_error` formats `error.without_url()`, as
  `gmail_client` and the emulator's push delivery already do.
- `crates/gmail_emulator/tests/calendar_spans.rs`: the real adapter against
  the emulator, with a captured subscriber, through a sync, a write, a
  watch and a request that fails to connect. It asserts the spans carry
  `calendar_id` and `system_calendar` and that neither the address nor its
  URL-encoded form appears anywhere. It fails on main, where the output
  holds `provider_calendar_id=ada@example.com` and the failed request's
  `…/calendars/ada%40example.com/events…`. It is a test binary of its own,
  following `crates/dictation/tests/whisper_tracing.rs`: alongside the
  crate's other tests, their callsite registrations can hide spans from the
  captured subscriber.
- `crates/gmail_emulator/AGENTS.md`: map line for the new test.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/gmail_emulator/tests/calendar_spans.rs`

## Prior art

_not recorded_
