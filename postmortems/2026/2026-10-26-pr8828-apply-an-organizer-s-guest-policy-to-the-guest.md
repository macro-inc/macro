---
pr: 8828
title: "fix(calendar): apply an organizer's guest policy to the guest copies Macro holds"
date: 2026-10-26
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - ".sqlx/query-8a8cea9e22035c727ffc658160b81534f9892d2dfee23a908e9c229a8254e50a.json"
  - ".sqlx/query-8c8bcc7cd2858540fdbd081ffd1fe7c36c67e568a6081e8dbbdc2e7f8a5262dd.json"
  - ".sqlx/query-e2c6ce788ac84c8a60bf65ea1bc2c3d8324104cea0765df0e0d7261b813185f9.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/guest_policy.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/guest_policy.rs"
  - "crates/calendar_events/src/outbound/pg/test/meeting_copies.rs"
  - "docs/agent-guide/calendar.md"
  - "services/calendar_service/src/calendar_backfill.rs"
severity: user-facing
source: enriched
---

# fix(calendar): apply an organizer's guest policy to the guest copies Macro holds

[#8828](https://github.com/macro-inc/macro/pull/8828), merged 2026-10-26.

## Symptom

After a calendar organizer turned off Invite Others, a guest could appear to add someone during the sync delay. The organizer's event did not gain the invitee and no invitation went out.

## Root cause

The guest's copy retained stale permissions until provider propagation and local sync caught up. Its stored policy still allowed the UI to offer the action.

## Fix

Event upserts use `pg/guest_policy.rs` to align held guest copies with the separately identified organizer copy when available. Calendar services schedule refreshes for the affected copies.

## How it was found

Dev measurements showed provider propagation taking several seconds, before the additional push-sync delay.

## Prevention

`crates/calendar_events/src/outbound/pg/test/guest_policy.rs` adds policy alignment coverage. Domain mutation and service tests also change for aligned copies.

## Prior art

- [#8830](https://github.com/macro-inc/macro/pull/8830): Uses the same organizer-copy selection rule for organizer writes.
