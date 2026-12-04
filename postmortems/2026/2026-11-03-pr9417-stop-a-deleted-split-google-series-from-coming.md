---
pr: 9417
title: "fix(calendar): stop a deleted split Google series from coming back"
date: 2026-11-03
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations/copy_writes.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/google/test/truncate.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): stop a deleted split Google series from coming back

[#9417](https://github.com/macro-inc/macro/pull/9417), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Deleting "This and following events" on a Google series that was split can bring the event back, and a second delete can then fail and roll the removal back, so the event blinks out and returns.

The cause is how Google stores a series split without moving it in time. Such a series has the id `<parent>_R<first start>`, its own UID and its parent's `created`. A change to its recurrence does not update it: Google answers with a new event under a new id and UID, at `sequence` + 1, and cancels the old id and every later `_R` slice of that parent. A plain series, and a split that moved the series in time (which gets an unrelated id), take the same patch in place and keep their id.

Macro keys an entity on the UID, so the echo creates a new entity, while the old entity keeps its source and every occurrence until the tombstone syncs. A repeat delete of that row reads the tombstone, patches it, and Google answers `400 badRequest`, which we return as `409 provider_rejected`.

**What has been reproduced and how.** On deployed dev, with a real `_R` series on test accounts, deleting from its second occurrence through the UI:

- the chip left, then came back about 7 s later;
- the echo created a new entity under a new id and UID, `sequence` 0 to 1, carrying our exact `UNTIL`, while the old entity kept its `_R` source and all three occurrences;
- sync retired the old entity about 5 s after that, along with the two later slices of the chain, on the organizer's and the guest's copies.

A control on a split series with a fresh id kept its id and UID, and an exact repeat of the delete returned 204.

**What has not been reproduced.** The repeat delete's 400 and 409 come from production traces and from tests, not from dev: dev's sync closed the window before a hand-driven repeat landed. The tombstone itself is inferred, since a Google read of the old id has not been observed directly. The `400` is on record in the traces, and the feed retires the id as cancelled. A scripted repeat on dev is planned against a new fixture.

## Fix

```
                      before                          after
delete 1   PATCH recurrence on the _R id     PATCH recurrence on the _R id
           echo: new id, new UID             echo: new id, new UID
           new entity created                new entity created
           old entity keeps its source       old source retired, same request
           ... visible until sync ...

delete 2   GET -> tombstone                  GET -> tombstone
(stale     PATCH -> 400                      read as gone, no PATCH
 copy)     409, optimistic removal           source retired, 204
           rolls back
```

Both halves are fixed, because each covers what the other cannot:

- **The state.** Retiring the old source in the request removes the stale row, so a repeat from the same calendar cannot happen. Refusal handling alone would still leave the event on the calendar with its future occurrences after a successful delete.
- **The refusal.** A row can still be stale after this: a copy on another inbox, or a later slice of the chain, stays until its own sync. A delete there reaches a tombstone, and now converges instead of failing.

A refusal Google means, on a series that still exists, keeps rolling back and showing the error: the event really is still there.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
