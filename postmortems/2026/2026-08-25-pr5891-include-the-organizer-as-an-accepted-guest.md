---
pr: 5891
title: "fix(calendar): include the organizer as an accepted guest"
date: 2026-08-25
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/toolset.rs"
  - "crates/calendar_events/src/outbound/email_service_mutations/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): include the organizer as an accepted guest

[#5891](https://github.com/macro-inc/macro/pull/5891), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

The HTTP body and the AI tool both send only the chips the user picked. `create_event` forwarded that list as-is. Guests therefore never saw the creator.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Red, then green, against the live crate tests.

- `cargo test -p calendar_events --lib create_includes_the_calendar_inbox` failed with `the creation-target inbox must be on the guest list`.
- The same test now passes.
- `create_does_not_duplicate_an_organizer` passes. A listed organizer is not inserted twice and is marked accepted.
- `cargo test -p calendar_events --features google --lib google_attendees_write_an_explicit` passes.
- `cargo test -p calendar_events --lib` is 54 passed, 0 failed.

I did not drive Google Calendar with two accounts. The unit path is the create draft sent to the provider.


<div><a href="https://cursor.com/agents/bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
