---
pr: 8760
title: "fix(calendar): answer an Outlook inbox's invitation card as that inbox"
date: 2026-10-24
area: "calendar"
crates:
  - "calendar_events"
paths:
  - ".sqlx/query-a51fb62f12b072f3adff0fe773a29fd227451234b6ab747abb08d021a8a2fcd4.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/invitations.rs"
  - "crates/calendar_events/src/outbound/pg/test/invitations.rs"
  - "crates/calendar_events/src/outbound/pg/test/meeting_uid.rs"
severity: user-facing
source: enriched
---

# fix(calendar): answer an Outlook inbox's invitation card as that inbox

[#8760](https://github.com/macro-inc/macro/pull/8760), merged 2026-10-24.

## Symptom

An invitation delivered to an Outlook inbox could resolve to another inbox, report no match, or report ambiguity even when the receiving inbox held a copy.

## Root cause

`pg/invitations.rs` matched raw iCalendar UIDs. Exchange wraps the organizer's UID in its imported event, so the receiving inbox's copy did not match.

## Fix

Candidate lookup uses `calendar_meeting_uid` to compare canonical UIDs. The resolver can then prefer the receiving `preferred_link_id` and answer through the corresponding account.

## How it was found

_not recorded_

## Prevention

The diff changes `crates/calendar_events/src/outbound/pg/test/invitations.rs` and `crates/calendar_events/src/outbound/pg/test/meeting_uid.rs` for invitation matching and canonical UIDs.

## Prior art

- [#8745](https://github.com/macro-inc/macro/pull/8745): Added the canonical meeting UID function.
