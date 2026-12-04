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
source: backfilled
---

# fix(calendar): answer an Outlook inbox's invitation card as that inbox

[#8760](https://github.com/macro-inc/macro/pull/8760), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

The invitation card in an email thread finds the reader's synced copy of the meeting by the invitation's UID (`pg/invitations.rs`). When a Google organizer invites an Outlook inbox, Exchange stores the copy it imports under its own UID, which wraps Google's. So the Outlook inbox's own copy never matched:

- if exactly one of the user's other inboxes held a Google copy, the Outlook inbox's card resolved to it and answered as that other address;
- if none did, the card said no match or still syncing;
- if several did, it called the match ambiguous.

## Fix

Invitation candidates now match by `calendar_meeting_uid`, the function #8745 added, which unwraps Exchange's UID and leaves other UIDs alone. `meeting_copies`, the mention preview and the export already pair copies this way. The resolver already prefers the copy on the inbox that received the email (`preferred_link_id`), so the Outlook inbox's card now resolves to its own copy and answers through Microsoft Graph as that inbox, the way a Google inbox's card answers as itself. A card read from no particular inbox still reports ambiguity when the meeting is on several inboxes, as before.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
