---
pr: 14453
title: "fix(calendar): keep an occurrence a Google guest is invited to alone"
date: 2026-12-07
area: "calendar"
crates:
  - "calendar_events_core"
  - "calendar_events_outbound"
  - "email_api_client_outbound"
paths:
  - "crates/calendar/calendar_events/core/src/models.rs"
  - "crates/calendar/calendar_events/core/src/mutations.rs"
  - "crates/calendar/calendar_events/core/src/mutations/test.rs"
  - "crates/calendar/calendar_events/core/src/ports.rs"
  - "crates/calendar/calendar_events/core/src/providers.rs"
  - "crates/calendar/calendar_events/outbound/src/google.rs"
  - "crates/calendar/calendar_events/outbound/src/google/test.rs"
  - "crates/calendar/calendar_events/outbound/src/google/test/held_occurrences.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test.rs"
  - "crates/calendar/calendar_events/outbound/src/pg/test/stand_in_copies.rs"
  - "crates/email/email_api_client/outbound/src/outlook/calendar.rs"
severity: user-facing
source: written
---

# fix(calendar): keep an occurrence a Google guest is invited to alone

[#14453](https://github.com/macro-inc/macro/pull/14453), opened 2026-12-07.

## Symptom

Someone invited to a single occurrence of a repeating Google event never saw
it in Macro, though Google showed it on their calendar and the invitation
mail arrived.

## Root cause

A calendar invited to only some occurrences holds those occurrences without
the series master. The incremental sync refreshed every changed occurrence's
series by reading its master on that calendar, found none, and reported the
series cancelled, so nothing was stored. The full snapshot already let an
occurrence stand in for a master it could not list; the incremental path had
no such fallback. An answer to such a stand-in had the same blind spot: it
addressed the series, found it gone, and removed the copy.

## Fix

The series refresh falls back to the occurrences the calendar holds (found by
iCalUID) and maps them with the earliest one standing in for the series, the
same pick as the full snapshot. A tombstone for the master in the same feed no
longer removes occurrences still held. Writing a Google copy on a calendar
replaces that calendar's earlier copy when either one is a stand-in, so the
master takes over when the guest is invited to the whole series; a schedule
the replaced copy wrote goes back to the canonical copy, as for any retired
copy. An answer to
a stand-in whose series the calendar does not hold patches the held
occurrences.

## How it was found

A user report, reproduced on dev with test accounts: the guest's syncs after
the invitation stored nothing.

## Prevention

Adapter tests modeled on captured Google Calendar responses cover the
invitation, uninviting one or all occurrences (including Google's 200 cancelled
tombstones and stripped `iCalUID` listing tombstones), keeping a second held
occurrence, the synced window, the snapshot and refresh picking the same
stand-in, and answers (both accepted and declined) to held, moved, cancelled,
unheld, and master-backed occurrences; repository tests cover the series
replacing a stand-in and back, fencing a delayed stand-in against a newer
master, and restoring the schedule when a stand-in is replaced.

## Prior art

- [#13807](https://github.com/macro-inc/macro/pull/13807): single-occurrence
  writes fall back to the series' iCalUID exception; test that a truly missing
  occurrence still resolves to nothing.
- [#9417](https://github.com/macro-inc/macro/pull/9417): keep a cancelled
  master apart from an absent one.
- [#6163](https://github.com/macro-inc/macro/pull/6163): dedupe occurrences of
  one series.
