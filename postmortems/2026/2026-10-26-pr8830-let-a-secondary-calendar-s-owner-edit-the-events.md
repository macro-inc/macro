---
pr: 8830
title: "fix(calendar): let a secondary calendar's owner edit the events made on it"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "web"
paths:
  - ".sqlx/query-1e940847546512da10cc8270591d9eb83caba353443c96fcfab9f37f9d33b0aa.json"
  - ".sqlx/query-26673e0c63c49bdcc93d0413bebfb6e68ee2e7bfe58f59a932329a11f23cfdfe.json"
  - ".sqlx/query-41c9b8b64954e28433337d9dcd878574dd0f831c81b7c5110b5f17fdb5cdca41.json"
  - ".sqlx/query-4516dcc374f177843056362d6ee78825fcd40ce8c536c97013ca815287a5c5c9.json"
  - ".sqlx/query-662d6d7de2b8ad270d128647bc46d1ea423d1991e14273f9fb7b92f41285ddc1.json"
  - ".sqlx/query-6a3169c9f261fe5c96f383935a87309bf4ee6dffc35917ec7110dd286a33c174.json"
  - ".sqlx/query-dbcdf16f753763951eb5fa555659dc7531c2cd4ee05941e1ce47f75f03d50e92.json"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/hooks/use-event-editor.test.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/acting.rs"
  - "crates/calendar_events/src/domain/acting/test.rs"
  - "crates/calendar_events/src/domain/capabilities.rs"
  - "crates/calendar_events/src/domain/capabilities/test.rs"
  - "crates/calendar_events/src/domain/changes/test.rs"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/copy_writes.rs"
  - "crates/calendar_events/src/domain/mutations/invite.rs"
  - "crates/calendar_events/src/domain/mutations/organizer_copy.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/mutations/test/guest_policy.rs"
  - "crates/calendar_events/src/domain/mutations/test/invite.rs"
  - "crates/calendar_events/src/domain/mutations/test/join.rs"
  - "crates/calendar_events/src/domain/mutations/test/organizer_copy.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/providers.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/organizer_calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): let a secondary calendar's owner edit the events made on it

[#8830](https://github.com/macro-inc/macro/pull/8830), merged 2026-10-26.

## Symptom

A user who created an event on a secondary Google calendar could see only RSVP controls
and two copies in Google.

## Root cause

Organizer capability compared the organizer address only with the inbox address, though
Google identified the secondary calendar as organizer. Event creation also added the
user's primary inbox as a guest, letting a guest copy become canonical.

## Fix

`crates/calendar_events/src/domain/acting.rs` and `capabilities.rs` recognize writable
organizer calendars. Mutation routing writes through the organizer copy. Secondary
calendar creation avoids inviting the inbox to solo events, and the web guest editor
keeps the organizer's own row when present.

## How it was found

A development repro showed a primary-calendar invitation syncing seconds after creation
and the composer locking.

## Prevention

Organizer capability, mutation routing, and repository coverage were added in
`crates/calendar_events/src/domain/capabilities/test.rs`,
`domain/mutations/test/organizer_copy.rs`, and `outbound/pg/test/organizer_calendar.rs`.
`apps/web/src/features/calendar/hooks/use-event-editor.test.ts` covers the editor.

## Prior art

- [#8557](https://github.com/macro-inc/macro/pull/8557): Enforces organizer and guest edit capability in the composer.
- [#8556](https://github.com/macro-inc/macro/pull/8556): Uses the copy's own inbox and provider for capability checks.
- [#5891](https://github.com/macro-inc/macro/pull/5891): Adds the inbox address to created events as an accepted guest.
