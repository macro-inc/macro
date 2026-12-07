---
pr: 12108
title: "fix(time-tracking): quiet the name so an entry's note reads as its own"
date: 2026-11-25
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/entry-list.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(time-tracking): quiet the name so an entry's note reads as its own

[#12108](https://github.com/macro-inc/macro/pull/12108), merged 2026-11-25.

## Symptom

A time entry's author and note could compete visually, making the note harder to
associate with its entry.

## Root cause

 `EntryRow` gave the author medium-weight full ink and `EntryNote` used a larger
full-ink font than the rest of the row.

## Fix

`apps/web/src/features/time-tracking/components/entry-list.tsx` uses muted regular text
for the author and row-sized full-ink text for the note. Rows with notes get a little
extra space below.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12073](https://github.com/macro-inc/macro/pull/12073): Introduces the time-entry layout this change refines.
