---
pr: 13708
title: "fix(calendar): undo only a failed change, not everything since it started"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/seeding.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): undo only a failed change, not everything since it started

[#13708](https://github.com/macro-inc/macro/pull/13708).

## Symptom

After two calendar changes failed one after the other, the first failed change showed again until the next refresh: rename one event, delete another, both fail, and the rename reappears when the delete fails. A change that arrived while an edit, invite or delete was out, such as an event synced from another device, vanished until the next refresh if that change failed.

## Root cause

A failed edit, invite or delete put back a snapshot of every week taken when it started (`snapshotOccurrenceViewports`). The snapshot already held the optimistic patches of changes started before it, including ones that later failed, and it knew nothing that arrived after it. #13699 re-applied later changes' held patches on top of the snapshot, but a snapshot cannot take an earlier patch back out or keep what a read brought in.

## Fix

`patchOccurrenceViewports` records, per week, each occurrence the write's patch changed or removed as it was before. A failed write puts back only those occurrences, on whatever the week shows by then, and re-applies the patches still held to them. It re-inserts an occurrence only if its own patch removed it, so one that a read moved stays where the read put it. A later write that recorded an occurrence with a failed or refused write's patch on it takes the older record instead. Released patches are kept while any outstanding write's record predates them.

## How it was found

Code review of #13699. A review of the first version of this fix found two regressions: a moved event shown twice, and a finished change lost between two failed edits. Both are covered by tests here.

## Prevention

`cache-notices.test.tsx` holds the week's reads when a change fails, so each case checks the undo itself rather than the refresh after it:

- an earlier change stays undone when a later one fails;
- both edits of one event fail;
- a later finished copy removal stays;
- a finished change between two failed edits stays;
- a refused queued copy removal stays undone;
- an event that arrived meanwhile stays;
- a moved event shows once.

Each part of the fix fails at least one of them.

## Prior art

- [#13699](https://github.com/macro-inc/macro/pull/13699) `postmortems/2026/2026-12-04-pr13699-keep-a-later-change-when-an-earlier-one-fails.md`: re-applied later changes over the snapshot; this replaces the snapshot.
- [#13573](https://github.com/macro-inc/macro/pull/13573) `postmortems/2026/2026-12-04-pr13573-keep-a-deleted-event-off-the-week-while-the-delete-is-out.md`: the held patches the undo re-applies.
- [#12523](https://github.com/macro-inc/macro/pull/12523): why the snapshot restored each week's answer order and source; the undo keeps the week's current answer, so its order and source still match it.
