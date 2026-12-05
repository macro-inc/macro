---
pr: 13807
title: "fix(calendar): change a repeating event's occurrence moved days away"
date: 2026-12-04
area: "calendar"
crates:
  - "calendar_events"
  - "gmail_emulator"
paths:
  - "crates/calendar/calendar_events/outbound/src/google.rs"
  - "crates/calendar/calendar_events/AGENTS.md"
  - "crates/testing/gmail_emulator/src/test/calendar/write.rs"
  - "crates/testing/gmail_emulator/tests/calendar_spans.rs"
severity: user-facing
source: written
---

# fix(calendar): change a repeating event's occurrence moved days away

[#13807](https://github.com/macro-inc/macro/pull/13807).

## Symptom

On a Google calendar, someone moved one occurrence of a weekly event three
days later, then edited it again as "this event". The edit was refused with
`occurrence_not_found` ("the targeted occurrence was not found on the recurring
event; the calendar was out of date and has been refreshed"), and again on
retry, although the occurrence was still there at its new time. Deleting it,
answering it or adding guests to it alone wrote nothing at Google.

## Root cause

The Google adapter resolves an occurrence (addressed by its original start) to
Google's instance id by listing `events.instances` over one day either side of
the original start and matching `originalStartTime`
(`instance_id_at`, and a copy of it in `delete_event_instance`). Google lists an
instance where it is now, so an occurrence moved more than a day away is never
in that window and reads as removed. All four occurrence-scoped writes
(update, delete, RSVP, add guests) share it.

## Fix

When the window holds no instance for the original start, the adapter looks
among the series' exceptions, which `events.list?iCalUID=` returns wherever
they moved (the same call every series refresh makes), and takes the live
exception of that series whose `originalStartTime` matches. A truly removed
occurrence still finds nothing and is handled as before: an edit or invite is
refused, a delete or answer writes nothing. `delete_event_instance`
now uses the same lookup, and each write's span records `instance_lookup`
(`near`, `moved`, `none`).

## How it was found

Two refused edits in production, 26 s apart, on the same occurrence. The stored
series showed it moved three days later by a Macro edit 15 minutes before, not
removed. On dev, a throwaway weekly series on a real Google calendar did the
same: after one occurrence moved three days, every edit of it was refused and
a "this event" delete answered 204 and left it in place.

## Prevention

`an_occurrence_moved_days_away_is_still_changed_and_deleted` runs the adapter
against the emulator, whose `events.instances` filters by an instance's current
time as Google does: it fails without the fallback. `calendar_spans` checks the
recorded lookup outcome.

## Prior art

- [#9915](https://github.com/macro-inc/macro/pull/9915): the same failure on Outlook, whose instance listing lacked `originalStart`; a lookup that misses an exception reads as a removed occurrence.
- [#5533](https://github.com/macro-inc/macro/pull/5533): introduced the instances lookup because Google's instance id format is not a contract; the fallback keeps to that and matches by `originalStartTime`.
- [#6405](https://github.com/macro-inc/macro/pull/6405): a moved exception is stored under its original recurrence id, which is the key the lookup must keep.
