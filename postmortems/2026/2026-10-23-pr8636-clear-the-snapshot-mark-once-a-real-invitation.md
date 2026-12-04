---
pr: 8636
title: "fix(calendar): clear the snapshot mark once a real invitation reaches the copy"
date: 2026-10-23
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/import.rs"
  - "crates/calendar_events/src/outbound/google/test/import.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): clear the snapshot mark once a real invitation reaches the copy

[#8636](https://github.com/macro-inc/macro/pull/8636), merged 2026-10-23.

## Symptom

A real invitation delivered to an existing copied calendar event still appeared as a snapshot, with RSVP and editing unavailable.

## Root cause

Sync treated the private snapshot marker as final even when the provider updated the attendee list on the same event.

## Fix

Update the snapshot classifier in the Google import path to look at the attendee list and pending response. Preserve real invitation status on later database syncs.

## How it was found

A development join-request walkthrough showed an invitation reusing the same provider event while the snapshot status remained set.

## Prevention

Cover invitation detection and persistence in `crates/calendar_events/src/outbound/google/test/import.rs` and `crates/calendar_events/src/outbound/pg/test.rs`.

## Prior art

- [#8607](https://github.com/macro-inc/macro/pull/8607): added the snapshot import representation.
