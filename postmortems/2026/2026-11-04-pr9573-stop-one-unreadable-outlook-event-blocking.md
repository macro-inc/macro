---
pr: 9573
title: "fix(calendar): stop one unreadable Outlook event blocking calendar sync"
date: 2026-11-04
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/recurrence.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/zones.rs"
severity: user-facing
source: enriched
---

# fix(calendar): stop one unreadable Outlook event blocking calendar sync

[#9573](https://github.com/macro-inc/macro/pull/9573), merged 2026-11-04.

## Symptom

One unreadable Outlook event could stop a calendar sync at the first pending event and leave all later events absent.

## Root cause

`recurrence::from_graph` could reject a Microsoft UTC alias when resolving a series end date. Sync retried the same pending event on every normalization error.

## Fix

The Outlook adapter recognizes the UTC alias and reports unreadable events with the rejected field. The sync checkpoint retires an unreadable copy and advances while preserving page membership for later changes.

## How it was found

A development calendar stopped at a weekly series after its recurrence was given an end date.

## Prevention

`crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs` covers unreadable-event handling, with recurrence coverage in `calendar/test.rs`.

## Prior art

None found.
