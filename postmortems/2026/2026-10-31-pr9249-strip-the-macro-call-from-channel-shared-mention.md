---
pr: 9249
title: "fix(calendar): strip the Macro call from channel-shared mention previews"
date: 2026-10-31
area: "calendar"
crates:
  - "calendar_events"
paths:
  - ".sqlx/query-305988961f4db0ae26c829c3a4185362f1134300cefe919efb569397271b61a6.json"
  - ".sqlx/query-4516dcc374f177843056362d6ee78825fcd40ce8c536c97013ca815287a5c5c9.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/ics.rs"
  - "crates/calendar_events/src/domain/ics/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/mention_join_link.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): strip the Macro call from channel-shared mention previews

[#9249](https://github.com/macro-inc/macro/pull/9249), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

A channel share exposes the meeting, not its guest list or join link: the `.ics` download and the imported snapshot both leave the Macro call out. The mention preview did not. It returned the shared copy's raw description and location, so `POST /calendar-events/preview`, the agent's `ReadCalendarEvent` and meeting-note references kept handing the join link to channel members who were never invited, even after the web card stopped showing it.

## Fix

- `domain/ics.rs`: the stripping moves out of `EventSnapshot::without_macro_call` into `content_without_macro_call`, so the preview applies the same rule. A description is now reduced to plain text only when it holds the link, as the doc comment already said. Before, a link in the location alone flattened it too. This applies to the snapshot as well.
- `outbound/pg.rs`: `mention_preview_from_row` strips when the row is the channel-share fallback. This sits in the repository, not `CalendarService`, because `reference_previews` (meeting notes) calls the repository directly and a service-level step would miss it. Anyone resolving to their own copy keeps the link, since the card's Join button reads it from the preview.
- The 4,000-character cap ran in SQL and the join line closes the description, so a long description reached the strip with that line sliced, leaving `Join Macro call: [https://macro.com/ap]` behind. Channel-share rows now come back uncapped and are capped after the strip. Holder rows keep the SQL cap, so their path is unchanged.
- The rest of the rule needed no change here. The preview has no `conference_url` field and no guest list, only `attendee_count`, which stays because a count is not the list.

As in the snapshot, a description holding the link is reduced to plain text to take the join line out, so a channel member's preview of such an event loses its rich text. A description without the link is left as written.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
