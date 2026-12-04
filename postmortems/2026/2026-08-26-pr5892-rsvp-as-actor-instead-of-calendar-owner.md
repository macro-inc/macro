---
pr: 5892
title: "fix(calendar): rsvp as actor instead of calendar owner"
date: 2026-08-26
area: "calendar"
crates:
  - "calendar_events"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-4bc9261979cc9d7efd0c2caa7a09cbb0748f5386de237ae04df72e73e594995a.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/calendarAttendee.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/mod.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(calendar): rsvp as actor instead of calendar owner

[#5892](https://github.com/macro-inc/macro/pull/5892), merged 2026-08-26.

## Symptom

_not recorded_

## Root cause

RSVP and `(you)` were built from every visible calendar email, owned and delegated. When Jackson acts through Jacob's inbox, that list still contains Jacob. The patch can hit Jacob's attendee row, and both guests can render as `(you)`.

Putting an event on Jackson's calendar is a destination, not agency. The clicker and the target grant stay separate.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p calendar_events --lib` — 65 passed
- `cargo test -p calendar_events --features google --lib` — 100 passed
- `cargo test -p calendar_events --features postgres --lib` — 106 passed
- `SQLX_OFFLINE=true RUSTFLAGS='-Dwarnings' cargo clippy -p calendar_events --features 'google,schema,inbound,postgres'` — clean

New coverage: `from_owned_does_not_add_addresses_that_were_not_supplied`, `rsvp_through_a_delegated_inbox_never_hands_the_subject_email_to_the_provider`, `rsvp_through_a_delegated_inbox_without_an_own_inbox_is_not_attendee_before_any_provider_call`, and `creation_target_actor_is_owned_inboxes_not_the_calendar_inbox`.

I did not drive two Google accounts through the product UI. The unit path is the attendee chosen for the RSVP patch and the remapped `is_self` flag.


<div><a href="https://cursor.com/agents/bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
