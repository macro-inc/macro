---
pr: 1188
title: "fix(routines): offer only labels from the inboxes an Email labeled trigger watches"
date: 2026-12-12
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/routine-email-labels.tsx"
  - "apps/web/src/features/routines/routine-email-labels.test.tsx"
  - "apps/web/src/features/routines/routine-triggers.tsx"
  - "docs/design/routines-redesign.md"
severity: user-facing
source: written
---

# fix(routines): offer only labels from the inboxes an Email labeled trigger watches

[#1188](https://github.com/macro-inc/macro-internal/pull/1188).

## Symptom

The Email labeled trigger's label picker listed labels from every inbox the
person reads, even when the trigger watched only some, so a person could pick
a label that never fires.

## Root cause

`routine-triggers.tsx` passed only the chosen labels to `RoutineEmailLabels`,
and its `createLabelGroups` grouped labels from every mail account link. Nothing
dropped chosen labels when the trigger's inboxes changed.

## Fix

`RoutineEmailLabels` takes the trigger's inboxes and lists only those inboxes'
labels (all when none is picked). `RoutineTriggers` prunes, on every change,
chosen labels whose inbox the trigger no longer watches (`labelsInInboxes`);
labels missing from the label list are kept.

## How it was found

User report, listed as open in `docs/design/routines-redesign.md`.

## Prevention

Unit tests in `routine-email-labels.test.tsx` for the filtered picker and for
`labelsInInboxes`.

## Prior art

None found; the picker came with the trigger in
[macro#12063](https://github.com/macro-inc/macro/pull/12063).
