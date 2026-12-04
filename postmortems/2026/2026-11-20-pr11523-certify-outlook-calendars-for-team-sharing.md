---
pr: 11523
title: "fix(calendar): certify Outlook calendars for team sharing"
date: 2026-11-20
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - ".sqlx/query-18c97155bcd48cd5e0f087e795879737a916a36d8b65afd54d901dffd47b2522.json"
  - ".sqlx/query-328dabe6209656b04affd2ee2ea2a738c4fa290a30bb16627e3dee2d46ce07fa.json"
  - ".sqlx/query-6c31932d2c58ff657c1bd804d3937187317ad203c49d65809966e7470bef1953.json"
  - ".sqlx/query-7e6c8c6e6d7c3665be5471680ba5aaec1a31b48bb4f3a489b9359f935c9201b5.json"
  - ".sqlx/query-971b3cd73f631d0045df6b12cdc56296f86a402b55d5ee6ffd0b398a144c3d08.json"
  - ".sqlx/query-af8c77041b4653fc273f2a3467c9b5b6bb20e9b0be75577f8bf4043b6c7747e6.json"
  - ".sqlx/query-ea223603d5984e46653cb2742424ce0fa1e00a83262fd61d855a75f6df21e8ff.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/source_access.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook/certification.rs"
  - "crates/calendar_events/src/outbound/pg/test/team_refresh.rs"
  - "crates/calendar_events/src/outbound/pg_team.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "docs/design/calendar-team-sharing.md"
severity: user-facing
source: backfilled
---

# fix(calendar): certify Outlook calendars for team sharing

[#11523](https://github.com/macro-inc/macro/pull/11523), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Team availability and the team out-of-office overlay read only calendars
certified for team sharing (`snapshot_normalization_version >= 1`), and only
sources verified under the calendar's current role. Only the Google sync
certified calendars. Every Outlook calendar stayed at version 0, so a teammate
asking for an Outlook user's availability got coverage `unavailable`, and an
Outlook user's out-of-office never reached the overlay.

## Fix

Outlook gets Google's certification, by precedent, adjusted for the way its
sync runs.

**Role.** The Outlook role is the one discovery already stores from Graph's
`canEdit`: `writer` when the mailbox can edit the calendar, `reader`
otherwise. Each source already records the role its read observed, and the
unchanged-read path already verifies it (`verify_source_access`). Graph has
no finer access level to compare, so a `canEdit` flip counts as the role
change, as a Google ACL role change does.

**Certify.** The round that finishes an Outlook full scan certifies its
calendar, and a delta round keeps a certificate the calendar already had.
This is the rule `commit_google_calendar_sync` applies: a full snapshot earns
the certificate and an incremental poll keeps it. A first import certifies
nothing until its whole window is in, since the near window never marks the
calendar synced.

**Schedule the scan.** Google's calendar-list sync clears an uncertified
calendar's sync state, and its full snapshot finishes in the same job. An
Outlook calendar is read in rounds of many claims (one event per claim), and
discovery runs on its own every five minutes. Clearing coverage at each
discovery would leave a large calendar `syncing` until its scan ends, so
discovery keeps the coverage and schedules a full scan instead
(`rescan_for_verification`):

- A `canEdit` change clears coverage (as before) and restarts any scan in
  progress, whose earlier reads carry the old role.
- An uncertified calendar, or one holding a source written since its last
  round under another role, gets one full scan unless one is already
  running. Secondary calendars already read every event each round. For a
  primary calendar, the full scan replaces its next delta.
- Discovery sees a source written under another role only until a round
  moves `synced_at` past it. So the round finish that would hide such a
  source schedules the full scan itself (`holds_stale_role`). Sources stored
  under no role are left out, since reading them again cannot verify them.

**Unreadable events.** Google fails a calendar's sync on an event it cannot
normalize, and that strictness is what the certificate vouches for. The
Outlook sync skips such an event, or an occurrence of a series, so the user's
own calendar keeps syncing. Certifying those calendars would let team

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/11523)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
